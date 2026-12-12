//! Clean-room MC 26.3 flowing fluid simulation, fluid interactions, waterlogging,
//! and bucket interactions over `ironleaf_model::WorldAccess`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use ironleaf_model::{
    BlockId, BlockPos, DimensionId, EntityWorldAccess, FluidId, VanillaBlockState, VanillaItemId,
    WorldAccess, WorldError,
    blocks::{
        self, block_from_name, block_meta, block_to_item, default_state, fluid_at,
        fluid_to_block_state, get_property, is_air, is_solid, is_waterlogged, side_flags,
        state_to_block, with_waterlogged,
    },
    items::item_from_name,
};

/// Vanilla `ServerLevel.MAX_SCHEDULED_TICKS_PER_TICK`.
pub const MAX_SCHEDULED_TICKS_PER_TICK: usize = 65_536;

/// Water spread parameters (`WaterFluid.java`).
pub const WATER_TICK_DELAY: u32 = 5;
pub const WATER_SLOPE_FIND_DISTANCE: u8 = 4;
pub const WATER_DROP_OFF: u8 = 1;
pub const INFINITE_WATER_SOURCE_NEIGHBORS: usize = 2;

/// Lava spread parameters (`LavaFluid.java`).
pub const LAVA_TICK_DELAY_OVERWORLD: u32 = 30;
pub const LAVA_TICK_DELAY_NETHER: u32 = 10;
pub const LAVA_SLOPE_FIND_DISTANCE_OVERWORLD: u8 = 2;
pub const LAVA_SLOPE_FIND_DISTANCE_NETHER: u8 = 4;
pub const LAVA_DROP_OFF_OVERWORLD: u8 = 2;
pub const LAVA_DROP_OFF_NETHER: u8 = 1;

/// Vanilla MC 26.3 sound indices (`assets/sounds.json` at `2b0e90a6`).
pub const SOUND_BUCKET_EMPTY: u16 = 223;
pub const SOUND_BUCKET_EMPTY_AXOLOTL: u16 = 224;
pub const SOUND_BUCKET_EMPTY_FISH: u16 = 225;
pub const SOUND_BUCKET_EMPTY_LAVA: u16 = 226;
pub const SOUND_BUCKET_EMPTY_POWDER_SNOW: u16 = 227;
pub const SOUND_BUCKET_EMPTY_SULFUR_CUBE: u16 = 228;
pub const SOUND_BUCKET_EMPTY_TADPOLE: u16 = 229;
pub const SOUND_BUCKET_FILL: u16 = 230;
pub const SOUND_BUCKET_FILL_LAVA: u16 = 233;
pub const SOUND_BUCKET_FILL_POWDER_SNOW: u16 = 234;
pub const SOUND_FIRE_EXTINGUISH: u16 = 641;

/// Vanilla MC 26.3 level event IDs (`assets/world_event.json` at `2b0e90a6`).
pub const LEVEL_EVENT_LAVA_FIZZ: u32 = 1501;
pub const LEVEL_EVENT_BLOCK_DESTROY: u32 = 2001;
pub const LEVEL_EVENT_WATER_EVAPORATING: u32 = 2009;

/// Vanilla `SpongeBlock` BFS constants (`SpongeBlock.java`).
pub const SPONGE_MAX_DEPTH: usize = 6;
pub const SPONGE_MAX_ABSORB: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FluidFamily {
    Water,
    Lava,
}

impl FluidFamily {
    #[inline]
    pub const fn from_fluid_id(fluid: FluidId) -> Option<Self> {
        if fluid.is_water() {
            Some(Self::Water)
        } else if fluid.is_lava() {
            Some(Self::Lava)
        } else {
            None
        }
    }

    #[inline]
    pub const fn source_fluid(self) -> FluidId {
        match self {
            Self::Water => FluidId::WATER,
            Self::Lava => FluidId::LAVA,
        }
    }

    #[inline]
    pub const fn flowing_fluid(self) -> FluidId {
        match self {
            Self::Water => FluidId::FLOWING_WATER,
            Self::Lava => FluidId::FLOWING_LAVA,
        }
    }

    #[inline]
    pub const fn tick_delay(self, dimension: DimensionId) -> u32 {
        match self {
            Self::Water => WATER_TICK_DELAY,
            Self::Lava => match dimension {
                DimensionId::Nether => LAVA_TICK_DELAY_NETHER,
                DimensionId::Overworld | DimensionId::End => LAVA_TICK_DELAY_OVERWORLD,
            },
        }
    }

    #[inline]
    pub const fn slope_find_distance(self, dimension: DimensionId) -> u8 {
        match self {
            Self::Water => WATER_SLOPE_FIND_DISTANCE,
            Self::Lava => match dimension {
                DimensionId::Nether => LAVA_SLOPE_FIND_DISTANCE_NETHER,
                DimensionId::Overworld | DimensionId::End => LAVA_SLOPE_FIND_DISTANCE_OVERWORLD,
            },
        }
    }

    #[inline]
    pub const fn drop_off(self, dimension: DimensionId) -> u8 {
        match self {
            Self::Water => WATER_DROP_OFF,
            Self::Lava => match dimension {
                DimensionId::Nether => LAVA_DROP_OFF_NETHER,
                DimensionId::Overworld | DimensionId::End => LAVA_DROP_OFF_OVERWORLD,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardinalDirection {
    West,
    East,
    Down,
    Up,
    North,
    South,
}

impl CardinalDirection {
    pub const HORIZONTAL: [Self; 4] = [Self::North, Self::South, Self::West, Self::East];

    /// `LiquidBlock.POSSIBLE_FLOW_DIRECTIONS` (`DOWN, SOUTH, NORTH, EAST, WEST`).
    pub const LIQUID_INTERACTION_ORDER: [Self; 5] =
        [Self::Down, Self::South, Self::North, Self::East, Self::West];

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
    const fn face_bit(self) -> u8 {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FluidState {
    pub fluid: FluidId,
    pub level: u8,
    pub falling: bool,
}

impl Default for FluidState {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl FluidState {
    pub const EMPTY: Self = Self {
        fluid: FluidId::EMPTY,
        level: 0,
        falling: false,
    };

    #[inline]
    pub const fn source(family: FluidFamily, falling: bool) -> Self {
        Self {
            fluid: family.source_fluid(),
            level: 8,
            falling,
        }
    }

    #[inline]
    pub const fn flowing(family: FluidFamily, level: u8, falling: bool) -> Self {
        let clamped = if level < 1 {
            1
        } else if level > 8 {
            8
        } else {
            level
        };
        Self {
            fluid: family.flowing_fluid(),
            level: clamped,
            falling,
        }
    }

    #[inline]
    pub fn from_block_state(state: VanillaBlockState) -> Self {
        match fluid_at(state) {
            Some((fluid, level, falling)) => Self {
                fluid,
                level,
                falling,
            },
            None => Self::EMPTY,
        }
    }

    #[inline]
    pub fn to_block_state(self) -> VanillaBlockState {
        fluid_to_block_state(self.fluid, self.level, self.falling)
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.fluid.is_empty() || self.level == 0
    }

    #[inline]
    pub const fn is_source(self) -> bool {
        self.fluid.is_still()
    }

    #[inline]
    pub const fn family(self) -> Option<FluidFamily> {
        FluidFamily::from_fluid_id(self.fluid)
    }

    #[inline]
    pub fn own_height(self) -> f32 {
        f32::from(self.level) / 9.0
    }

    /// Vanilla `FluidState.getHeight(BlockGetter, BlockPos)`: `1.0` if the block above
    /// holds the same fluid family, otherwise `own_height()`.
    #[inline]
    pub fn height_at(self, world: &dyn WorldAccess, pos: BlockPos) -> f32 {
        let Some(fam) = self.family() else {
            return 0.0;
        };
        let above = CardinalDirection::Up.offset(pos);
        if world.geometry().contains_y(above.y)
            && let Ok(above_state) = world.get_block(above)
            && FluidState::from_block_state(above_state).family() == Some(fam)
        {
            return 1.0;
        }
        self.own_height()
    }

    /// Vanilla `FluidState.canBeReplacedWith` (`WaterFluid` / `LavaFluid`).
    pub fn can_be_replaced_with(self, incoming: FluidFamily, dir: CardinalDirection) -> bool {
        let Some(existing) = self.family() else {
            return true;
        };
        match existing {
            FluidFamily::Water => dir == CardinalDirection::Down && incoming != FluidFamily::Water,
            FluidFamily::Lava => {
                self.own_height() >= 0.444_444_45 && incoming == FluidFamily::Water
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidRuleConfig {
    pub water_source_conversion: bool,
    pub lava_source_conversion: bool,
}

impl Default for FluidRuleConfig {
    fn default() -> Self {
        Self {
            water_source_conversion: true,
            lava_source_conversion: false,
        }
    }
}

impl FluidRuleConfig {
    #[inline]
    pub const fn can_convert_to_source(self, family: FluidFamily) -> bool {
        match family {
            FluidFamily::Water => self.water_source_conversion,
            FluidFamily::Lava => self.lava_source_conversion,
        }
    }
}

/// Bounded scheduled fluid tick queue (`MAX_SCHEDULED_TICKS_PER_TICK = 65_536`).
#[derive(Debug, Clone, Default)]
pub struct FluidTickQueue {
    by_tick: BTreeMap<u64, Vec<(BlockPos, FluidId, i8)>>,
    pending_keys: HashSet<(BlockPos, u8, u64)>,
    total_queued: usize,
}

impl FluidTickQueue {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.total_queued
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.total_queued == 0
    }

    pub fn clear(&mut self) {
        self.by_tick.clear();
        self.pending_keys.clear();
        self.total_queued = 0;
    }

    /// Schedules a fluid tick at `current_tick + delay`, deduplicated per `(pos, fluid, target_tick)`.
    pub fn schedule(
        &mut self,
        pos: BlockPos,
        fluid: FluidId,
        delay: u32,
        current_tick: u64,
        priority: i8,
    ) -> bool {
        if fluid.is_empty() || self.total_queued >= MAX_SCHEDULED_TICKS_PER_TICK {
            return false;
        }
        let target_tick = current_tick.saturating_add(u64::from(delay));
        let key = (pos, fluid.0, target_tick);
        if !self.pending_keys.insert(key) {
            return false;
        }
        self.by_tick
            .entry(target_tick)
            .or_default()
            .push((pos, fluid, priority));
        self.total_queued += 1;
        true
    }

    /// Drains up to `limit` due fluid ticks whose `trigger_tick <= current_tick`, ordered by
    /// tick, then priority (lower first), then insertion order.
    pub fn drain_due(&mut self, current_tick: u64, limit: usize) -> Vec<(BlockPos, FluidId)> {
        let cap = limit.min(MAX_SCHEDULED_TICKS_PER_TICK);
        let mut out = Vec::new();
        let due_ticks: Vec<u64> = self
            .by_tick
            .range(..=current_tick)
            .map(|(&t, _)| t)
            .collect();

        for tick in due_ticks {
            if out.len() >= cap {
                break;
            }
            let Some(mut entries) = self.by_tick.remove(&tick) else {
                continue;
            };
            entries.sort_by_key(|&(_, _, prio)| prio);
            let remaining = cap - out.len();
            if entries.len() <= remaining {
                for (pos, fluid, _) in entries {
                    self.pending_keys.remove(&(pos, fluid.0, tick));
                    self.total_queued = self.total_queued.saturating_sub(1);
                    out.push((pos, fluid));
                }
            } else {
                let tail = entries.split_off(remaining);
                for (pos, fluid, _) in entries {
                    self.pending_keys.remove(&(pos, fluid.0, tick));
                    self.total_queued = self.total_queued.saturating_sub(1);
                    out.push((pos, fluid));
                }
                self.by_tick.insert(tick, tail);
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FluidTickOutcome {
    pub changed_blocks: Vec<(BlockPos, VanillaBlockState)>,
    pub interaction_conversions: usize,
    pub washed_drops: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AquaticBucketMob {
    Cod,
    Salmon,
    Pufferfish,
    TropicalFish,
    Axolotl,
    Tadpole,
    SulfurCube,
}

impl AquaticBucketMob {
    #[inline]
    pub const fn empty_sound(self) -> u16 {
        match self {
            Self::Cod | Self::Salmon | Self::Pufferfish | Self::TropicalFish => {
                SOUND_BUCKET_EMPTY_FISH
            }
            Self::Axolotl => SOUND_BUCKET_EMPTY_AXOLOTL,
            Self::Tadpole => SOUND_BUCKET_EMPTY_TADPOLE,
            Self::SulfurCube => SOUND_BUCKET_EMPTY_SULFUR_CUBE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BucketOutcome {
    pub success: bool,
    pub result_item: VanillaItemId,
    pub target_pos: BlockPos,
    pub evaporated: bool,
    pub spawned_mob: Option<AquaticBucketMob>,
    pub changed_blocks: Vec<(BlockPos, VanillaBlockState)>,
}

/// Checks if a block state has the `waterlogged` property (`SimpleWaterloggedBlock`).
#[inline]
pub fn is_waterloggable(state: VanillaBlockState) -> bool {
    get_property(state, "waterlogged").is_some()
}

/// Returns true if the block state is in MC 26.3 `#minecraft:washed_away_by_fluids` or replaceable
/// fluid/air (note: waterloggable blocks are handled separately via `is_waterloggable`).
pub fn is_washed_away_by_fluid(state: VanillaBlockState) -> bool {
    if is_air(state) {
        return true;
    }
    let Some(bid) = state_to_block(state) else {
        return false;
    };
    let Some(meta) = block_meta(bid) else {
        return false;
    };
    let name = meta.name;
    if matches!(
        name,
        "air"
            | "cave_air"
            | "void_air"
            | "water"
            | "lava"
            | "fire"
            | "soul_fire"
            | "tall_seagrass"
            | "seagrass"
            | "kelp"
            | "kelp_plant"
            | "wall_torch"
            | "redstone_wall_torch"
            | "soul_wall_torch"
            | "copper_wall_torch"
            | "torch"
            | "redstone_torch"
            | "soul_torch"
            | "copper_torch"
            | "attached_pumpkin_stem"
            | "attached_melon_stem"
            | "pumpkin_stem"
            | "melon_stem"
            | "weeping_vines"
            | "weeping_vines_plant"
            | "twisting_vines"
            | "twisting_vines_plant"
            | "cave_vines"
            | "cave_vines_plant"
            | "big_dripleaf"
            | "big_dripleaf_stem"
            | "small_dripleaf"
            | "bamboo_sapling"
            | "cobweb"
            | "snow"
            | "end_rod"
            | "chorus_plant"
            | "chorus_flower"
            | "scaffolding"
            | "powder_snow"
            | "short_grass"
            | "tall_grass"
            | "fern"
            | "large_fern"
            | "dead_bush"
            | "bush"
            | "short_dry_grass"
            | "tall_dry_grass"
            | "dandelion"
            | "golden_dandelion"
            | "torchflower"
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
            | "wither_rose"
            | "lily_of_the_valley"
            | "brown_mushroom"
            | "red_mushroom"
            | "redstone_wire"
            | "wheat"
            | "lever"
            | "cactus_flower"
            | "vine"
            | "glow_lichen"
            | "resin_clump"
            | "nether_wart"
            | "tripwire_hook"
            | "tripwire"
            | "carrots"
            | "potatoes"
            | "light"
            | "sunflower"
            | "lilac"
            | "rose_bush"
            | "peony"
            | "torchflower_crop"
            | "pitcher_crop"
            | "pitcher_plant"
            | "beetroots"
            | "sweet_berry_bush"
            | "warped_fungus"
            | "warped_roots"
            | "nether_sprouts"
            | "crimson_fungus"
            | "crimson_roots"
            | "spore_blossom"
            | "pink_petals"
            | "wildflowers"
            | "leaf_litter"
            | "hanging_roots"
            | "frogspawn"
            | "pale_hanging_moss"
            | "open_eyeblossom"
            | "closed_eyeblossom"
            | "firefly_bush"
            | "repeater"
            | "lily_pad"
            | "cocoa"
            | "comparator"
            | "sea_pickle"
            | "moss_carpet"
            | "heavy_core"
            | "pale_moss_carpet"
            | "red_shrub"
            | "shelf_mushroom"
            | "straw_bed"
            | "rail"
            | "powered_rail"
            | "detector_rail"
            | "activator_rail"
            | "flower_pot"
            | "azalea"
            | "flowering_azalea"
            | "mangrove_propagule"
    ) {
        return true;
    }

    name.ends_with("_sapling")
        || name.ends_with("_button")
        || name.ends_with("_carpet")
        || name.ends_with("_candle")
        || name.ends_with("_skull")
        || name.ends_with("_head")
        || name.ends_with("copper_golem_statue")
        || name.ends_with("_coral")
        || name.ends_with("_coral_fan")
        || name.ends_with("_coral_wall_fan")
        || name.starts_with("potted_")
}

/// Maps a washed-away block to its canonical MC 26.3 dropped item (handling wall/crop variants).
pub fn washed_block_drop_item(block_id: BlockId) -> Option<VanillaItemId> {
    let name = block_meta(block_id)?.name;
    let item_name_override = match name {
        "air" | "cave_air" | "void_air" | "water" | "lava" | "fire" | "soul_fire"
        | "powder_snow" | "frogspawn" | "light" => return None,
        "wall_torch" => Some("torch"),
        "soul_wall_torch" => Some("soul_torch"),
        "redstone_wall_torch" => Some("redstone_torch"),
        "copper_wall_torch" => Some("copper_torch"),
        "redstone_wire" => Some("redstone"),
        "wheat" => Some("wheat_seeds"),
        "carrots" => Some("carrot"),
        "potatoes" => Some("potato"),
        "beetroots" => Some("beetroot_seeds"),
        "pumpkin_stem" | "attached_pumpkin_stem" => Some("pumpkin_seeds"),
        "melon_stem" | "attached_melon_stem" => Some("melon_seeds"),
        "torchflower_crop" => Some("torchflower_seeds"),
        "pitcher_crop" => Some("pitcher_pod"),
        "cocoa" => Some("cocoa_beans"),
        "sweet_berry_bush" => Some("sweet_berries"),
        "kelp_plant" => Some("kelp"),
        "weeping_vines_plant" => Some("weeping_vines"),
        "twisting_vines_plant" => Some("twisting_vines"),
        "cave_vines" | "cave_vines_plant" => Some("glow_berries"),
        "big_dripleaf_stem" => Some("big_dripleaf"),
        "bamboo_sapling" => Some("bamboo"),
        "tall_seagrass" => Some("seagrass"),
        "skeleton_wall_skull" => Some("skeleton_skull"),
        "wither_skeleton_wall_skull" => Some("wither_skeleton_skull"),
        "zombie_wall_head" => Some("zombie_head"),
        "player_wall_head" => Some("player_head"),
        "creeper_wall_head" => Some("creeper_head"),
        "dragon_wall_head" => Some("dragon_head"),
        "piglin_wall_head" => Some("piglin_head"),
        _ if name.starts_with("potted_") => Some(name.strip_prefix("potted_").unwrap_or(name)),
        _ => None,
    };

    if let Some(override_name) = item_name_override {
        return item_from_name(override_name).filter(|id| id.0 != 0);
    }
    block_to_item(block_id).filter(|id| id.0 != 0)
}

#[inline]
fn has_full_cube_collision(state: VanillaBlockState) -> bool {
    let shapes = blocks::collision_shapes(state);
    if shapes.len() == 1
        && let Some(box_shape) = blocks::shape_box(shapes[0])
    {
        return box_shape.min == [0.0, 0.0, 0.0] && box_shape.max == [1.0, 1.0, 1.0];
    }
    false
}

#[inline]
fn face_occludes_fluid(state: VanillaBlockState, dir: CardinalDirection) -> bool {
    if has_full_cube_collision(state) {
        return true;
    }
    let shapes = blocks::collision_shapes(state);
    if shapes.is_empty() {
        return false;
    }
    // Check if any collision box covers the full face on `dir`
    let sf = side_flags(state);
    if (sf & dir.face_bit()) != 0 && is_solid(state) {
        return true;
    }
    false
}

/// Matches `FlowingFluid.canPassThroughWall`.
fn can_pass_through_wall(
    dir: CardinalDirection,
    source_state: VanillaBlockState,
    target_state: VanillaBlockState,
) -> bool {
    if has_full_cube_collision(target_state) || has_full_cube_collision(source_state) {
        return false;
    }
    let source_empty = blocks::collision_shapes(source_state).is_empty();
    let target_empty = blocks::collision_shapes(target_state).is_empty();
    if source_empty && target_empty {
        return true;
    }
    !(face_occludes_fluid(source_state, dir) && face_occludes_fluid(target_state, dir.opposite()))
}

#[inline]
fn can_hold_any_fluid(state: VanillaBlockState) -> bool {
    is_waterloggable(state) || is_washed_away_by_fluid(state)
}

#[inline]
fn can_hold_specific_fluid(state: VanillaBlockState, family: FluidFamily) -> bool {
    if is_waterloggable(state) {
        family == FluidFamily::Water && !is_waterlogged(state)
    } else {
        is_washed_away_by_fluid(state)
    }
}

#[inline]
fn can_maybe_pass_through(
    dir: CardinalDirection,
    source_state: VanillaBlockState,
    target_state: VanillaBlockState,
    family: FluidFamily,
) -> bool {
    let target_fluid = FluidState::from_block_state(target_state);
    if target_fluid.family() == Some(family) && target_fluid.is_source() {
        return false;
    }
    can_hold_any_fluid(target_state) && can_pass_through_wall(dir, source_state, target_state)
}

#[inline]
fn can_pass_through(
    dir: CardinalDirection,
    source_state: VanillaBlockState,
    target_state: VanillaBlockState,
    family: FluidFamily,
) -> bool {
    can_maybe_pass_through(dir, source_state, target_state, family)
        && can_hold_specific_fluid(target_state, family)
}

fn is_water_hole(
    top_state: VanillaBlockState,
    bottom_state: VanillaBlockState,
    family: FluidFamily,
) -> bool {
    if !can_pass_through_wall(CardinalDirection::Down, top_state, bottom_state) {
        return false;
    }
    let bottom_fluid = FluidState::from_block_state(bottom_state);
    if bottom_fluid.family() == Some(family) {
        return true;
    }
    can_hold_any_fluid(bottom_state) && can_hold_specific_fluid(bottom_state, family)
}

struct SpreadContext<'a> {
    world: &'a dyn WorldAccess,
    state_cache: HashMap<BlockPos, VanillaBlockState>,
    hole_cache: HashMap<BlockPos, bool>,
}

impl<'a> SpreadContext<'a> {
    fn new(world: &'a dyn WorldAccess) -> Self {
        Self {
            world,
            state_cache: HashMap::with_capacity(64),
            hole_cache: HashMap::with_capacity(64),
        }
    }

    fn block_state(&mut self, pos: BlockPos) -> VanillaBlockState {
        if let Some(&cached) = self.state_cache.get(&pos) {
            return cached;
        }
        let st = self.world.get_block(pos).unwrap_or(VanillaBlockState::AIR);
        self.state_cache.insert(pos, st);
        st
    }

    fn is_hole(&mut self, pos: BlockPos, family: FluidFamily) -> bool {
        if let Some(&cached) = self.hole_cache.get(&pos) {
            return cached;
        }
        let state = self.block_state(pos);
        let below_pos = CardinalDirection::Down.offset(pos);
        let below_state = self.block_state(below_pos);
        let hole = self.world.geometry().contains_y(below_pos.y)
            && is_water_hole(state, below_state, family);
        self.hole_cache.insert(pos, hole);
        hole
    }
}

/// Clean-room MC 26.3 `FlowingFluid` simulator over `WorldAccess`.
pub struct FlowingFluidSimulator;

impl FlowingFluidSimulator {
    /// Computes the updated `FluidState` at `pos` (`FlowingFluid.getNewLiquid`).
    pub fn get_new_liquid(
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        family: FluidFamily,
        config: FluidRuleConfig,
    ) -> FluidState {
        let dim = world.dimension();
        let mut highest_neighbor: u8 = 0;
        let mut neighbor_sources: usize = 0;

        for dir in CardinalDirection::HORIZONTAL {
            let rel_pos = dir.offset(pos);
            let Ok(rel_state) = world.get_block(rel_pos) else {
                continue;
            };
            let rel_fluid = FluidState::from_block_state(rel_state);
            if rel_fluid.family() == Some(family) && can_pass_through_wall(dir, state, rel_state) {
                if rel_fluid.is_source() {
                    neighbor_sources += 1;
                }
                highest_neighbor = highest_neighbor.max(rel_fluid.level);
            }
        }

        if neighbor_sources >= INFINITE_WATER_SOURCE_NEIGHBORS
            && config.can_convert_to_source(family)
        {
            let below_pos = CardinalDirection::Down.offset(pos);
            if let Ok(below_state) = world.get_block(below_pos) {
                let below_fluid = FluidState::from_block_state(below_state);
                if is_solid(below_state)
                    || (below_fluid.family() == Some(family) && below_fluid.is_source())
                {
                    return FluidState::source(family, false);
                }
            }
        }

        let above_pos = CardinalDirection::Up.offset(pos);
        if world.geometry().contains_y(above_pos.y)
            && let Ok(above_state) = world.get_block(above_pos)
        {
            let above_fluid = FluidState::from_block_state(above_state);
            if !above_fluid.is_empty()
                && above_fluid.family() == Some(family)
                && can_pass_through_wall(CardinalDirection::Up, state, above_state)
            {
                return FluidState::flowing(family, 8, true);
            }
        }

        let drop = family.drop_off(dim);
        if highest_neighbor <= drop {
            FluidState::EMPTY
        } else {
            FluidState::flowing(family, highest_neighbor - drop, false)
        }
    }

    fn source_neighbor_count(world: &dyn WorldAccess, pos: BlockPos, family: FluidFamily) -> usize {
        let mut count = 0;
        for dir in CardinalDirection::HORIZONTAL {
            if let Ok(rel) = world.get_block(dir.offset(pos)) {
                let fs = FluidState::from_block_state(rel);
                if fs.family() == Some(family) && fs.is_source() {
                    count += 1;
                }
            }
        }
        count
    }

    fn get_slope_distance(
        context: &mut SpreadContext<'_>,
        pos: BlockPos,
        pass: u8,
        from: CardinalDirection,
        state: VanillaBlockState,
        family: FluidFamily,
        max_dist: u8,
    ) -> u16 {
        let mut lowest: u16 = 1000;
        for dir in CardinalDirection::HORIZONTAL {
            if dir == from {
                continue;
            }
            let test_pos = dir.offset(pos);
            if !context.world.geometry().contains_y(test_pos.y) {
                continue;
            }
            let test_state = context.block_state(test_pos);
            if can_pass_through(dir, state, test_state, family) {
                if context.is_hole(test_pos, family) {
                    return u16::from(pass);
                }
                if pass < max_dist {
                    let v = Self::get_slope_distance(
                        context,
                        test_pos,
                        pass + 1,
                        dir.opposite(),
                        test_state,
                        family,
                        max_dist,
                    );
                    if v < lowest {
                        lowest = v;
                    }
                }
            }
        }
        lowest
    }

    fn get_spread(
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        family: FluidFamily,
        config: FluidRuleConfig,
    ) -> Vec<(CardinalDirection, FluidState)> {
        let dim = world.dimension();
        let max_dist = family.slope_find_distance(dim);
        let mut lowest: u16 = 1000;
        let mut result: Vec<(CardinalDirection, FluidState)> = Vec::with_capacity(4);

        let mut candidates: [(CardinalDirection, VanillaBlockState, FluidState); 4] = [(
            CardinalDirection::North,
            VanillaBlockState::AIR,
            FluidState::EMPTY,
        ); 4];
        let mut cand_len = 0usize;

        for dir in CardinalDirection::HORIZONTAL {
            let test_pos = dir.offset(pos);
            let Ok(test_state) = world.get_block(test_pos) else {
                continue;
            };
            if can_maybe_pass_through(dir, state, test_state, family) {
                let new_fluid = Self::get_new_liquid(world, test_pos, test_state, family, config);
                if let Some(new_family) = new_fluid.family()
                    && can_hold_specific_fluid(test_state, new_family)
                {
                    candidates[cand_len] = (dir, test_state, new_fluid);
                    cand_len += 1;
                }
            }
        }

        if cand_len == 0 {
            return result;
        }

        let mut context = SpreadContext::new(world);
        for &(dir, test_state, new_fluid) in &candidates[..cand_len] {
            let test_pos = dir.offset(pos);
            let distance = if context.is_hole(test_pos, family) {
                0
            } else {
                Self::get_slope_distance(
                    &mut context,
                    test_pos,
                    1,
                    dir.opposite(),
                    test_state,
                    family,
                    max_dist,
                )
            };

            if distance < lowest {
                result.clear();
                lowest = distance;
            }
            if distance <= lowest {
                let existing = FluidState::from_block_state(test_state);
                if let Some(nf) = new_fluid.family()
                    && existing.can_be_replaced_with(nf, dir)
                {
                    result.push((dir, new_fluid));
                }
            }
        }

        result
    }

    fn before_destroying_block(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        family: FluidFamily,
        outcome: &mut FluidTickOutcome,
    ) {
        if is_air(state) {
            return;
        }
        match family {
            FluidFamily::Water => {
                if let Some(bid) = state_to_block(state)
                    && let Some(item) = washed_block_drop_item(bid)
                {
                    let drop_pos = [
                        f64::from(pos.x) + 0.5,
                        f64::from(pos.y) + 0.5,
                        f64::from(pos.z) + 0.5,
                    ];
                    if entities.spawn_item(drop_pos, item, 1).is_ok() {
                        outcome.washed_drops += 1;
                    }
                }
                let _ = world.remove_block_entity(pos);
            }
            FluidFamily::Lava => {
                entities.emit_level_event(pos, LEVEL_EVENT_LAVA_FIZZ, 0);
            }
        }
    }

    /// Checks MC 26.3 lava+water (`obsidian`/`cobblestone`/`stone`) and lava+soul_soil+blue_ice (`basalt`)
    /// interactions at `pos` (`LiquidBlock.shouldSpreadLiquid`). Returns `true` if the block at `pos`
    /// solidified into a solid block.
    pub fn check_fluid_interactions(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        outcome: &mut FluidTickOutcome,
    ) -> bool {
        let Ok(state) = world.get_block(pos) else {
            return false;
        };
        let fluid_state = FluidState::from_block_state(state);
        if fluid_state.family() != Some(FluidFamily::Lava) {
            return false;
        }

        let below_pos = CardinalDirection::Down.offset(pos);
        let soul_soil_id = block_from_name("soul_soil");
        let blue_ice_id = block_from_name("blue_ice");
        let is_over_soul_soil = world
            .get_block(below_pos)
            .ok()
            .and_then(state_to_block)
            .is_some_and(|bid| Some(bid) == soul_soil_id);

        for dir in CardinalDirection::LIQUID_INTERACTION_ORDER {
            let neighbor_pos = dir.opposite().offset(pos);
            let Ok(neighbor_state) = world.get_block(neighbor_pos) else {
                continue;
            };
            let neighbor_fluid = FluidState::from_block_state(neighbor_state);

            if neighbor_fluid.family() == Some(FluidFamily::Water) {
                let target_name = if fluid_state.is_source() {
                    "obsidian"
                } else {
                    "cobblestone"
                };
                if let Some(target_block) = block_from_name(target_name).and_then(default_state)
                    && world.set_block(pos, target_block).is_ok()
                {
                    entities.emit_level_event(pos, LEVEL_EVENT_LAVA_FIZZ, 0);
                    outcome.changed_blocks.push((pos, target_block));
                    outcome.interaction_conversions += 1;
                    return true;
                }
            }

            if is_over_soul_soil
                && state_to_block(neighbor_state).is_some_and(|bid| Some(bid) == blue_ice_id)
                && let Some(basalt) = block_from_name("basalt").and_then(default_state)
                && world.set_block(pos, basalt).is_ok()
            {
                entities.emit_level_event(pos, LEVEL_EVENT_LAVA_FIZZ, 0);
                outcome.changed_blocks.push((pos, basalt));
                outcome.interaction_conversions += 1;
                return true;
            }
        }

        false
    }

    /// Triggers interaction checks for `pos` and its 6 neighbors (used when water is placed adjacent
    /// to existing lava so the neighboring lava converts to obsidian/cobblestone).
    pub fn check_neighbor_interactions(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        outcome: &mut FluidTickOutcome,
    ) {
        let _ = Self::check_fluid_interactions(world, entities, pos, outcome);
        for dir in CardinalDirection::LIQUID_INTERACTION_ORDER {
            let npos = dir.offset(pos);
            let _ = Self::check_fluid_interactions(world, entities, npos, outcome);
        }
        let up = CardinalDirection::Up.offset(pos);
        let _ = Self::check_fluid_interactions(world, entities, up, outcome);
    }

    #[allow(clippy::too_many_arguments)]
    fn spread_to(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        queue: &mut FluidTickQueue,
        pos: BlockPos,
        state: VanillaBlockState,
        dir: CardinalDirection,
        target: FluidState,
        current_tick: u64,
        source_family: FluidFamily,
        outcome: &mut FluidTickOutcome,
    ) {
        if dir == CardinalDirection::Down
            && source_family == FluidFamily::Lava
            && FluidState::from_block_state(state).family() == Some(FluidFamily::Water)
        {
            if let Some(raw_bid) = state_to_block(state)
                && matches!(block_meta(raw_bid).map(|m| m.name), Some("water"))
                && let Some(stone) = block_from_name("stone").and_then(default_state)
                && world.set_block(pos, stone).is_ok()
            {
                outcome.changed_blocks.push((pos, stone));
                outcome.interaction_conversions += 1;
            }
            entities.emit_level_event(pos, LEVEL_EVENT_LAVA_FIZZ, 0);
            return;
        }

        if target.family() == Some(FluidFamily::Water) {
            let existing_fluid = FluidState::from_block_state(state);
            if existing_fluid.family() == Some(FluidFamily::Lava) {
                let target_name = if existing_fluid.is_source() {
                    "obsidian"
                } else {
                    "cobblestone"
                };
                if let Some(solidified) = block_from_name(target_name).and_then(default_state)
                    && world.set_block(pos, solidified).is_ok()
                {
                    entities.emit_level_event(pos, LEVEL_EVENT_LAVA_FIZZ, 0);
                    outcome.changed_blocks.push((pos, solidified));
                    outcome.interaction_conversions += 1;
                }
                return;
            }
        }

        if is_waterloggable(state) {
            if target.family() == Some(FluidFamily::Water)
                && !is_waterlogged(state)
                && let Some(wl) = with_waterlogged(state, true)
                && world.set_block(pos, wl).is_ok()
            {
                outcome.changed_blocks.push((pos, wl));
                let delay = FluidFamily::Water.tick_delay(world.dimension());
                queue.schedule(pos, FluidId::WATER, delay, current_tick, 0);
                world.schedule_fluid_tick(pos, delay, 0);
            }
            return;
        }

        if !is_air(state) && FluidState::from_block_state(state).is_empty() {
            Self::before_destroying_block(world, entities, pos, state, source_family, outcome);
        }

        let new_block = target.to_block_state();
        if world.set_block(pos, new_block).is_ok() {
            outcome.changed_blocks.push((pos, new_block));
            Self::check_neighbor_interactions(world, entities, pos, outcome);
            if let Ok(after) = world.get_block(pos)
                && let Some(tf) = FluidState::from_block_state(after).family()
            {
                let delay = tf.tick_delay(world.dimension());
                queue.schedule(pos, target.fluid, delay, current_tick, 0);
                world.schedule_fluid_tick(pos, delay, 0);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spread_to_sides(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        queue: &mut FluidTickQueue,
        pos: BlockPos,
        fluid_state: FluidState,
        state: VanillaBlockState,
        family: FluidFamily,
        current_tick: u64,
        config: FluidRuleConfig,
        outcome: &mut FluidTickOutcome,
    ) {
        let drop = family.drop_off(world.dimension());
        let neighbor_level = if fluid_state.falling {
            7
        } else {
            fluid_state.level.saturating_sub(drop)
        };
        if neighbor_level == 0 {
            return;
        }
        let spreads = Self::get_spread(world, pos, state, family, config);
        for (dir, new_neighbor_fluid) in spreads {
            let neighbor_pos = dir.offset(pos);
            let Ok(neighbor_state) = world.get_block(neighbor_pos) else {
                continue;
            };
            Self::spread_to(
                world,
                entities,
                queue,
                neighbor_pos,
                neighbor_state,
                dir,
                new_neighbor_fluid,
                current_tick,
                family,
                outcome,
            );
        }
    }

    /// Reschedules all 6 cardinal neighbors that currently contain a fluid so draining or
    /// level reductions propagate through downstream streams.
    pub fn reschedule_neighbor_fluids(
        world: &mut dyn WorldAccess,
        queue: &mut FluidTickQueue,
        pos: BlockPos,
        current_tick: u64,
    ) {
        let neighbors = [
            CardinalDirection::West,
            CardinalDirection::East,
            CardinalDirection::Down,
            CardinalDirection::Up,
            CardinalDirection::North,
            CardinalDirection::South,
        ];
        for dir in neighbors {
            let npos = dir.offset(pos);
            if !world.geometry().contains_y(npos.y) {
                continue;
            }
            let Ok(nstate) = world.get_block(npos) else {
                continue;
            };
            let nf = FluidState::from_block_state(nstate);
            if let Some(nfamily) = nf.family() {
                let delay = nfamily.tick_delay(world.dimension());
                queue.schedule(npos, nf.fluid, delay, current_tick, 0);
                world.schedule_fluid_tick(npos, delay, 0);
            }
        }
    }

    /// Vanilla `LavaFluid.getSpreadDelay`: multiplies base tick delay (`30` Overworld / `10` Nether)
    /// by `4` (`120` / `40`) when receding (`!old.falling && !new.falling && new_h > old_h && rng.nextInt(4) != 0`).
    pub fn get_spread_delay(
        world: &dyn WorldAccess,
        pos: BlockPos,
        old_fluid: FluidState,
        new_fluid: FluidState,
        rng_next_int_4: u8,
    ) -> u32 {
        let Some(family) = new_fluid.family().or_else(|| old_fluid.family()) else {
            return 0;
        };
        let mut result = family.tick_delay(world.dimension());
        if family == FluidFamily::Lava
            && !old_fluid.is_empty()
            && !new_fluid.is_empty()
            && !old_fluid.falling
            && !new_fluid.falling
            && new_fluid.height_at(world, pos) > old_fluid.height_at(world, pos)
            && (rng_next_int_4 % 4) != 0
        {
            result *= 4;
        }
        result
    }

    /// Executes one scheduled fluid tick at `pos` (`FlowingFluid.tick` + `spread`).
    pub fn tick_fluid_at(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        queue: &mut FluidTickQueue,
        pos: BlockPos,
        current_tick: u64,
        config: FluidRuleConfig,
    ) -> FluidTickOutcome {
        let mut outcome = FluidTickOutcome::default();
        let Ok(mut state) = world.get_block(pos) else {
            return outcome;
        };
        let mut fluid_state = FluidState::from_block_state(state);
        let Some(family) = fluid_state.family() else {
            return outcome;
        };

        if Self::check_fluid_interactions(world, entities, pos, &mut outcome) {
            return outcome;
        }
        if family == FluidFamily::Water {
            for dir in CardinalDirection::LIQUID_INTERACTION_ORDER {
                let npos = dir.offset(pos);
                if world.geometry().contains_y(npos.y) {
                    let _ = Self::check_fluid_interactions(world, entities, npos, &mut outcome);
                }
            }
        }

        if !fluid_state.is_source() && !is_waterloggable(state) {
            let new_fluid = Self::get_new_liquid(world, pos, state, family, config);
            let roll = deterministic_fluid_roll_4(current_tick, pos);
            let tick_delay = Self::get_spread_delay(world, pos, fluid_state, new_fluid, roll);

            if new_fluid.is_empty() {
                fluid_state = FluidState::EMPTY;
                state = VanillaBlockState::AIR;
                if world.set_block(pos, state).is_ok() {
                    outcome.changed_blocks.push((pos, state));
                    Self::reschedule_neighbor_fluids(world, queue, pos, current_tick);
                }
            } else if new_fluid != fluid_state {
                fluid_state = new_fluid;
                state = new_fluid.to_block_state();
                if world.set_block(pos, state).is_ok() {
                    outcome.changed_blocks.push((pos, state));
                    Self::reschedule_neighbor_fluids(world, queue, pos, current_tick);
                    if !Self::check_fluid_interactions(world, entities, pos, &mut outcome) {
                        queue.schedule(pos, new_fluid.fluid, tick_delay, current_tick, 0);
                        world.schedule_fluid_tick(pos, tick_delay, 0);
                    } else {
                        return outcome;
                    }
                }
            }
        }

        if fluid_state.is_empty() {
            return outcome;
        }

        // Spread downwards first (`FlowingFluid.spread`)
        let below_pos = CardinalDirection::Down.offset(pos);
        if world.geometry().contains_y(below_pos.y)
            && let Ok(below_state) = world.get_block(below_pos)
        {
            let below_fluid = FluidState::from_block_state(below_state);
            if can_maybe_pass_through(CardinalDirection::Down, state, below_state, family) {
                let new_below = Self::get_new_liquid(world, below_pos, below_state, family, config);
                let new_below_family = new_below.family().unwrap_or(family);
                if below_fluid.can_be_replaced_with(new_below_family, CardinalDirection::Down)
                    && can_hold_specific_fluid(below_state, new_below_family)
                {
                    Self::spread_to(
                        world,
                        entities,
                        queue,
                        below_pos,
                        below_state,
                        CardinalDirection::Down,
                        new_below,
                        current_tick,
                        family,
                        &mut outcome,
                    );
                    if Self::source_neighbor_count(world, pos, family) >= 3 {
                        Self::spread_to_sides(
                            world,
                            entities,
                            queue,
                            pos,
                            fluid_state,
                            state,
                            family,
                            current_tick,
                            config,
                            &mut outcome,
                        );
                    }
                    return outcome;
                }
            }

            if fluid_state.is_source() || !is_water_hole(state, below_state, family) {
                Self::spread_to_sides(
                    world,
                    entities,
                    queue,
                    pos,
                    fluid_state,
                    state,
                    family,
                    current_tick,
                    config,
                    &mut outcome,
                );
            }
        } else {
            Self::spread_to_sides(
                world,
                entities,
                queue,
                pos,
                fluid_state,
                state,
                family,
                current_tick,
                config,
                &mut outcome,
            );
        }

        outcome
    }

    /// Processes all due fluid ticks for `current_tick`, capped at `MAX_SCHEDULED_TICKS_PER_TICK`.
    pub fn step_fluid_ticks(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        queue: &mut FluidTickQueue,
        current_tick: u64,
        config: FluidRuleConfig,
    ) -> FluidTickOutcome {
        let mut combined = FluidTickOutcome::default();
        let due = queue.drain_due(current_tick, MAX_SCHEDULED_TICKS_PER_TICK);
        for (pos, _fluid) in due {
            let step = Self::tick_fluid_at(world, entities, queue, pos, current_tick, config);
            combined.changed_blocks.extend(step.changed_blocks);
            combined.interaction_conversions += step.interaction_conversions;
            combined.washed_drops += step.washed_drops;
        }
        combined
    }
}

#[inline]
fn deterministic_fluid_roll_4(current_tick: u64, pos: BlockPos) -> u8 {
    let mut z = current_tick
        .wrapping_add((pos.x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add((pos.y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add((pos.z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) & 3) as u8
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpongeAbsorbOutcome {
    pub absorbed_count: usize,
    pub converted_to_wet: bool,
    pub changed_blocks: Vec<(BlockPos, VanillaBlockState)>,
}

/// Vanilla `SpongeBlock` (`SpongeBlock.java:29-98`): BFS water absorption (`depth <= 6`, `count <= 64`).
pub struct SpongeBlock;

impl SpongeBlock {
    const ALL_DIRECTIONS: [CardinalDirection; 6] = [
        CardinalDirection::Down,
        CardinalDirection::Up,
        CardinalDirection::North,
        CardinalDirection::South,
        CardinalDirection::West,
        CardinalDirection::East,
    ];

    /// Attempts to absorb water around `pos` via vanilla `BlockPos.breadthFirstTraversal`
    /// (`maxDepth = 6`, `maxCount = 65` -> at most `64` absorbed blocks).
    pub fn try_absorb_water(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> SpongeAbsorbOutcome {
        let mut outcome = SpongeAbsorbOutcome::default();
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        queue.push_back((pos, 0_usize));
        let mut accepted_nodes = 0_usize;

        while let Some((cur, depth)) = queue.pop_front() {
            if !visited.insert(cur) {
                continue;
            }
            let accepted = if cur == pos {
                true
            } else if !world.geometry().contains_y(cur.y) {
                false
            } else if let Ok(state) = world.get_block(cur) {
                let fluid = FluidState::from_block_state(state);
                let is_water_plant = state_to_block(state).and_then(block_meta).is_some_and(|m| {
                    matches!(m.name, "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass")
                });
                if fluid.family() != Some(FluidFamily::Water) && !is_water_plant {
                    false
                } else if is_waterloggable(state) && is_waterlogged(state) {
                    if let Some(drained) = with_waterlogged(state, false)
                        && world.set_block(cur, drained).is_ok()
                    {
                        outcome.changed_blocks.push((cur, drained));
                        true
                    } else {
                        false
                    }
                } else if state_to_block(state)
                    .and_then(block_meta)
                    .is_some_and(|m| m.name == "water")
                {
                    if world.set_block(cur, VanillaBlockState::AIR).is_ok() {
                        outcome.changed_blocks.push((cur, VanillaBlockState::AIR));
                        true
                    } else {
                        false
                    }
                } else if is_water_plant {
                    if let Some(bid) = state_to_block(state)
                        && let Some(item) = washed_block_drop_item(bid)
                    {
                        let _ = entities.spawn_item(
                            [
                                f64::from(cur.x) + 0.5,
                                f64::from(cur.y) + 0.5,
                                f64::from(cur.z) + 0.5,
                            ],
                            item,
                            1,
                        );
                    }
                    let _ = world.remove_block_entity(cur);
                    if world.set_block(cur, VanillaBlockState::AIR).is_ok() {
                        outcome.changed_blocks.push((cur, VanillaBlockState::AIR));
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };

            if !accepted {
                continue;
            }
            accepted_nodes += 1;
            if accepted_nodes > SPONGE_MAX_ABSORB {
                break;
            }
            if depth < SPONGE_MAX_DEPTH {
                for dir in Self::ALL_DIRECTIONS {
                    queue.push_back((dir.offset(cur), depth + 1));
                }
            }
        }

        if accepted_nodes > 1 {
            outcome.absorbed_count = accepted_nodes - 1;
            if let Some(wet) = block_from_name("wet_sponge").and_then(default_state)
                && world.set_block(pos, wet).is_ok()
            {
                outcome.converted_to_wet = true;
                outcome.changed_blocks.push((pos, wet));
            }
            entities.emit_level_event(pos, LEVEL_EVENT_BLOCK_DESTROY, 89);
        }
        outcome
    }
}

/// Vanilla `WetSpongeBlock` (`WetSpongeBlock.java:22-29`): dries immediately in water-evaporating dimensions.
pub struct WetSpongeBlock;

impl WetSpongeBlock {
    /// Converts `wet_sponge` at `pos` to `sponge` and emits `levelEvent 2009` when `WATER_EVAPORATES`
    /// (`DimensionId::Nether`). Returns `true` if dried.
    pub fn on_place(
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> bool {
        if world.dimension() != DimensionId::Nether {
            return false;
        }
        let Some(dry) = block_from_name("sponge").and_then(default_state) else {
            return false;
        };
        if world.set_block(pos, dry).is_ok() {
            entities.emit_level_event(pos, LEVEL_EVENT_WATER_EVAPORATING, 0);
            true
        } else {
            false
        }
    }
}

/// Identifies the MC 26.3 bucket kind from a `VanillaItemId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BucketKind {
    Empty,
    Water,
    Lava,
    PowderSnow,
    AquaticMob(AquaticBucketMob),
}

fn classify_bucket(item: VanillaItemId) -> Option<BucketKind> {
    if Some(item) == item_from_name("bucket") {
        Some(BucketKind::Empty)
    } else if Some(item) == item_from_name("water_bucket") {
        Some(BucketKind::Water)
    } else if Some(item) == item_from_name("lava_bucket") {
        Some(BucketKind::Lava)
    } else if Some(item) == item_from_name("powder_snow_bucket") {
        Some(BucketKind::PowderSnow)
    } else if Some(item) == item_from_name("cod_bucket") {
        Some(BucketKind::AquaticMob(AquaticBucketMob::Cod))
    } else if Some(item) == item_from_name("salmon_bucket") {
        Some(BucketKind::AquaticMob(AquaticBucketMob::Salmon))
    } else if Some(item) == item_from_name("pufferfish_bucket") {
        Some(BucketKind::AquaticMob(AquaticBucketMob::Pufferfish))
    } else if Some(item) == item_from_name("tropical_fish_bucket") {
        Some(BucketKind::AquaticMob(AquaticBucketMob::TropicalFish))
    } else if Some(item) == item_from_name("axolotl_bucket") {
        Some(BucketKind::AquaticMob(AquaticBucketMob::Axolotl))
    } else if Some(item) == item_from_name("tadpole_bucket") {
        Some(BucketKind::AquaticMob(AquaticBucketMob::Tadpole))
    } else if Some(item) == item_from_name("sulfur_cube_bucket") {
        Some(BucketKind::AquaticMob(AquaticBucketMob::SulfurCube))
    } else {
        None
    }
}

/// Simulates using a bucket item (`bucket`, `water_bucket`, `lava_bucket`, `powder_snow_bucket`,
/// or aquatic mob buckets) at `clicked_pos` on `face` (`BucketItem.use` / `emptyContents`).
#[allow(clippy::too_many_arguments)]
pub fn use_bucket(
    world: &mut dyn WorldAccess,
    entities: &mut dyn EntityWorldAccess,
    queue: &mut FluidTickQueue,
    item: VanillaItemId,
    clicked_pos: BlockPos,
    face: CardinalDirection,
    sneaking: bool,
    current_tick: u64,
) -> Result<BucketOutcome, WorldError> {
    let empty_bucket_id = item_from_name("bucket").unwrap_or(VanillaItemId::AIR);
    let Some(kind) = classify_bucket(item) else {
        return Ok(BucketOutcome {
            success: false,
            result_item: item,
            target_pos: clicked_pos,
            evaporated: false,
            spawned_mob: None,
            changed_blocks: Vec::new(),
        });
    };

    if kind == BucketKind::Empty {
        let state = world.get_block(clicked_pos)?;
        let sound_pos = [
            f64::from(clicked_pos.x) + 0.5,
            f64::from(clicked_pos.y) + 0.5,
            f64::from(clicked_pos.z) + 0.5,
        ];

        // 1. Waterlogged block pickup (`SimpleWaterloggedBlock.pickupBlock`)
        if is_waterlogged(state)
            && let Some(unlogged) = with_waterlogged(state, false)
            && let Some(water_bucket) = item_from_name("water_bucket")
        {
            world.set_block(clicked_pos, unlogged)?;
            FlowingFluidSimulator::reschedule_neighbor_fluids(
                world,
                queue,
                clicked_pos,
                current_tick,
            );
            entities.emit_sound(sound_pos, SOUND_BUCKET_FILL, 1.0, 1.0);
            return Ok(BucketOutcome {
                success: true,
                result_item: water_bucket,
                target_pos: clicked_pos,
                evaporated: false,
                spawned_mob: None,
                changed_blocks: vec![(clicked_pos, unlogged)],
            });
        }

        // 2. Water / Lava source pickup (`LiquidBlock.pickupBlock`)
        let fs = FluidState::from_block_state(state);
        if fs.is_source()
            && let Some(bid) = state_to_block(state)
            && matches!(block_meta(bid).map(|m| m.name), Some("water" | "lava"))
        {
            let (filled_name, sound) = match fs.family() {
                Some(FluidFamily::Water) => ("water_bucket", SOUND_BUCKET_FILL),
                Some(FluidFamily::Lava) => ("lava_bucket", SOUND_BUCKET_FILL_LAVA),
                None => ("bucket", SOUND_BUCKET_FILL),
            };
            if let Some(filled_item) = item_from_name(filled_name) {
                world.set_block(clicked_pos, VanillaBlockState::AIR)?;
                FlowingFluidSimulator::reschedule_neighbor_fluids(
                    world,
                    queue,
                    clicked_pos,
                    current_tick,
                );
                entities.emit_sound(sound_pos, sound, 1.0, 1.0);
                return Ok(BucketOutcome {
                    success: true,
                    result_item: filled_item,
                    target_pos: clicked_pos,
                    evaporated: false,
                    spawned_mob: None,
                    changed_blocks: vec![(clicked_pos, VanillaBlockState::AIR)],
                });
            }
        }

        // 3. Powder snow pickup
        if state_to_block(state).is_some_and(|bid| Some(bid) == block_from_name("powder_snow"))
            && let Some(ps_bucket) = item_from_name("powder_snow_bucket")
        {
            world.set_block(clicked_pos, VanillaBlockState::AIR)?;
            entities.emit_sound(sound_pos, SOUND_BUCKET_FILL_POWDER_SNOW, 1.0, 1.0);
            return Ok(BucketOutcome {
                success: true,
                result_item: ps_bucket,
                target_pos: clicked_pos,
                evaporated: false,
                spawned_mob: None,
                changed_blocks: vec![(clicked_pos, VanillaBlockState::AIR)],
            });
        }

        return Ok(BucketOutcome {
            success: false,
            result_item: item,
            target_pos: clicked_pos,
            evaporated: false,
            spawned_mob: None,
            changed_blocks: Vec::new(),
        });
    }

    // Placement (`water_bucket`, `lava_bucket`, `powder_snow_bucket`, aquatic mob buckets)
    let clicked_state = world.get_block(clicked_pos)?;
    let offset_pos = face.offset(clicked_pos);
    let places_water = matches!(kind, BucketKind::Water | BucketKind::AquaticMob(_));

    if kind == BucketKind::PowderSnow {
        let target = if is_air(clicked_state) {
            clicked_pos
        } else {
            offset_pos
        };
        if !world.geometry().contains_y(target.y) {
            return Ok(BucketOutcome {
                success: false,
                result_item: item,
                target_pos: target,
                evaporated: false,
                spawned_mob: None,
                changed_blocks: Vec::new(),
            });
        }
        let target_state = world.get_block(target)?;
        if is_air(target_state)
            && let Some(ps_state) = block_from_name("powder_snow").and_then(default_state)
        {
            world.set_block(target, ps_state)?;
            entities.emit_sound(
                [
                    f64::from(target.x) + 0.5,
                    f64::from(target.y) + 0.5,
                    f64::from(target.z) + 0.5,
                ],
                SOUND_BUCKET_EMPTY_POWDER_SNOW,
                1.0,
                1.0,
            );
            return Ok(BucketOutcome {
                success: true,
                result_item: empty_bucket_id,
                target_pos: target,
                evaporated: false,
                spawned_mob: None,
                changed_blocks: vec![(target, ps_state)],
            });
        }
        return Ok(BucketOutcome {
            success: false,
            result_item: item,
            target_pos: target,
            evaporated: false,
            spawned_mob: None,
            changed_blocks: Vec::new(),
        });
    }

    let primary_pos = if places_water && is_waterloggable(clicked_state) && !sneaking {
        clicked_pos
    } else {
        offset_pos
    };

    let family = if places_water {
        FluidFamily::Water
    } else {
        FluidFamily::Lava
    };
    let spawned_mob = match kind {
        BucketKind::AquaticMob(m) => Some(m),
        _ => None,
    };
    let empty_sound = match kind {
        BucketKind::Lava => SOUND_BUCKET_EMPTY_LAVA,
        BucketKind::AquaticMob(m) => m.empty_sound(),
        _ => SOUND_BUCKET_EMPTY,
    };

    let candidates = if primary_pos != offset_pos {
        [Some(primary_pos), Some(offset_pos)]
    } else {
        [Some(primary_pos), None]
    };

    for target in candidates.into_iter().flatten() {
        if !world.geometry().contains_y(target.y) {
            continue;
        }
        let target_state = world.get_block(target)?;
        let can_waterlog =
            places_water && is_waterloggable(target_state) && !is_waterlogged(target_state);
        let may_replace = is_washed_away_by_fluid(target_state);
        let can_place_inside = is_air(target_state) || ((may_replace || can_waterlog) && !sneaking);
        if !can_place_inside {
            continue;
        }

        let sound_pos = [
            f64::from(target.x) + 0.5,
            f64::from(target.y) + 0.5,
            f64::from(target.z) + 0.5,
        ];

        // Nether water evaporation (`BucketItem.emptyContents` line 165)
        if places_water && world.dimension() == DimensionId::Nether {
            entities.emit_sound(sound_pos, SOUND_FIRE_EXTINGUISH, 0.5, 2.6);
            entities.emit_level_event(target, LEVEL_EVENT_WATER_EVAPORATING, 0);
            return Ok(BucketOutcome {
                success: true,
                result_item: empty_bucket_id,
                target_pos: target,
                evaporated: true,
                spawned_mob,
                changed_blocks: Vec::new(),
            });
        }

        let mut changed = Vec::new();
        if can_waterlog && let Some(wl) = with_waterlogged(target_state, true) {
            world.set_block(target, wl)?;
            changed.push((target, wl));
            let delay = family.tick_delay(world.dimension());
            queue.schedule(target, FluidId::WATER, delay, current_tick, 0);
            world.schedule_fluid_tick(target, delay, 0);
            entities.emit_sound(sound_pos, empty_sound, 1.0, 1.0);
            return Ok(BucketOutcome {
                success: true,
                result_item: empty_bucket_id,
                target_pos: target,
                evaporated: false,
                spawned_mob,
                changed_blocks: changed,
            });
        }

        let target_fluid = FluidState::from_block_state(target_state);
        if places_water && target_fluid.family() == Some(FluidFamily::Lava) {
            let solidified_name = if target_fluid.is_source() {
                "obsidian"
            } else {
                "cobblestone"
            };
            if let Some(solidified) = block_from_name(solidified_name).and_then(default_state) {
                world.set_block(target, solidified)?;
                changed.push((target, solidified));
                entities.emit_level_event(target, LEVEL_EVENT_LAVA_FIZZ, 0);
                entities.emit_sound(sound_pos, empty_sound, 1.0, 1.0);
                return Ok(BucketOutcome {
                    success: true,
                    result_item: empty_bucket_id,
                    target_pos: target,
                    evaporated: false,
                    spawned_mob,
                    changed_blocks: changed,
                });
            }
        }

        if may_replace && FluidState::from_block_state(target_state).is_empty() {
            let mut drop_outcome = FluidTickOutcome::default();
            FlowingFluidSimulator::before_destroying_block(
                world,
                entities,
                target,
                target_state,
                family,
                &mut drop_outcome,
            );
        }

        let placed_state = FluidState::source(family, false).to_block_state();
        world.set_block(target, placed_state)?;
        changed.push((target, placed_state));

        let mut int_outcome = FluidTickOutcome::default();
        FlowingFluidSimulator::check_neighbor_interactions(
            world,
            entities,
            target,
            &mut int_outcome,
        );
        changed.extend(int_outcome.changed_blocks);

        if let Ok(after_state) = world.get_block(target)
            && FluidState::from_block_state(after_state).family() == Some(family)
        {
            let delay = family.tick_delay(world.dimension());
            queue.schedule(target, family.source_fluid(), delay, current_tick, 0);
            world.schedule_fluid_tick(target, delay, 0);
        }

        entities.emit_sound(sound_pos, empty_sound, 1.0, 1.0);
        return Ok(BucketOutcome {
            success: true,
            result_item: empty_bucket_id,
            target_pos: target,
            evaporated: false,
            spawned_mob,
            changed_blocks: changed,
        });
    }

    Ok(BucketOutcome {
        success: false,
        result_item: item,
        target_pos: primary_pos,
        evaporated: false,
        spawned_mob: None,
        changed_blocks: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::BlockEntityRecord;

    struct TestWorld {
        dim: DimensionId,
        blocks: HashMap<BlockPos, VanillaBlockState>,
        block_entities: HashMap<BlockPos, BlockEntityRecord>,
        scheduled_fluids: Vec<(BlockPos, u32, i8)>,
        tick: u64,
    }

    impl TestWorld {
        fn new(dim: DimensionId) -> Self {
            Self {
                dim,
                blocks: HashMap::new(),
                block_entities: HashMap::new(),
                scheduled_fluids: Vec::new(),
                tick: 0,
            }
        }

        fn fill_floor(&mut self, y: i32, block: VanillaBlockState) {
            for x in -12..=12 {
                for z in -12..=12 {
                    self.blocks.insert(BlockPos { x, y, z }, block);
                }
            }
        }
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

        fn schedule_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
            self.scheduled_fluids.push((pos, delay, priority));
        }

        fn world_tick(&self) -> u64 {
            self.tick
        }
    }

    #[derive(Default)]
    struct TestEntities {
        items: Vec<([f64; 3], VanillaItemId, u8)>,
        sounds: Vec<([f64; 3], u16, f32, f32)>,
        level_events: Vec<(BlockPos, u32, i32)>,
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
        block_from_name(name)
            .and_then(default_state)
            .ok_or_else(|| format!("missing block {name}"))
    }

    fn item_named(name: &str) -> Result<VanillaItemId, String> {
        item_from_name(name).ok_or_else(|| format!("missing item {name}"))
    }

    #[test]
    fn water_spreads_horizontally_and_downward_and_forms_infinite_source() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut queue = FluidTickQueue::new();
        let stone = state_named("stone")?;
        world.fill_floor(63, stone);

        // Two water sources separated by 1 air block at (0, 64, 0) -> infinite source!
        let water_src = FluidState::source(FluidFamily::Water, false).to_block_state();
        world
            .set_block(BlockPos { x: -1, y: 64, z: 0 }, water_src)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 1, y: 64, z: 0 }, water_src)
            .map_err(|e| format!("{e:?}"))?;
        queue.schedule(BlockPos { x: -1, y: 64, z: 0 }, FluidId::WATER, 5, 0, 0);
        queue.schedule(BlockPos { x: 1, y: 64, z: 0 }, FluidId::WATER, 5, 0, 0);

        for t in 1..=15 {
            world.tick = t;
            FlowingFluidSimulator::step_fluid_ticks(
                &mut world,
                &mut entities,
                &mut queue,
                t,
                FluidRuleConfig::default(),
            );
        }

        let center = world
            .get_block(BlockPos { x: 0, y: 64, z: 0 })
            .map_err(|e| format!("{e:?}"))?;
        assert!(FluidState::from_block_state(center).is_source());

        // Slope finding test: hole 2 blocks east attracts flow only toward east
        let mut slope_world = TestWorld::new(DimensionId::Overworld);
        slope_world.fill_floor(63, stone);
        slope_world
            .set_block(BlockPos { x: 2, y: 63, z: 0 }, VanillaBlockState::AIR)
            .map_err(|e| format!("{e:?}"))?;
        slope_world
            .set_block(BlockPos { x: 0, y: 64, z: 0 }, water_src)
            .map_err(|e| format!("{e:?}"))?;
        let mut sq = FluidTickQueue::new();
        sq.schedule(BlockPos { x: 0, y: 64, z: 0 }, FluidId::WATER, 5, 0, 0);
        FlowingFluidSimulator::step_fluid_ticks(
            &mut slope_world,
            &mut entities,
            &mut sq,
            5,
            FluidRuleConfig::default(),
        );
        let east = slope_world
            .get_block(BlockPos { x: 1, y: 64, z: 0 })
            .map_err(|e| format!("{e:?}"))?;
        let west = slope_world
            .get_block(BlockPos { x: -1, y: 64, z: 0 })
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(FluidState::from_block_state(east).level, 7);
        assert!(FluidState::from_block_state(west).is_empty());
        Ok(())
    }

    #[test]
    fn water_and_lava_interactions_and_basalt_generator() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let stone = state_named("stone")?;
        world.fill_floor(63, stone);

        // Water next to lava source -> obsidian
        let lava_src = FluidState::source(FluidFamily::Lava, false).to_block_state();
        let water_src = FluidState::source(FluidFamily::Water, false).to_block_state();
        world
            .set_block(BlockPos { x: 0, y: 64, z: 0 }, lava_src)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 1, y: 64, z: 0 }, water_src)
            .map_err(|e| format!("{e:?}"))?;
        let mut out = FluidTickOutcome::default();
        assert!(FlowingFluidSimulator::check_fluid_interactions(
            &mut world,
            &mut entities,
            BlockPos { x: 0, y: 64, z: 0 },
            &mut out
        ));
        assert_eq!(
            world
                .get_block(BlockPos { x: 0, y: 64, z: 0 })
                .map_err(|e| format!("{e:?}"))?,
            state_named("obsidian")?
        );

        // Water next to flowing lava -> cobblestone
        let flowing_lava = FluidState::flowing(FluidFamily::Lava, 6, false).to_block_state();
        world
            .set_block(BlockPos { x: 4, y: 64, z: 0 }, flowing_lava)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 5, y: 64, z: 0 }, water_src)
            .map_err(|e| format!("{e:?}"))?;
        assert!(FlowingFluidSimulator::check_fluid_interactions(
            &mut world,
            &mut entities,
            BlockPos { x: 4, y: 64, z: 0 },
            &mut out
        ));
        assert_eq!(
            world
                .get_block(BlockPos { x: 4, y: 64, z: 0 })
                .map_err(|e| format!("{e:?}"))?,
            state_named("cobblestone")?
        );

        // Lava over soul_soil touching blue_ice -> basalt
        world
            .set_block(BlockPos { x: -4, y: 63, z: 0 }, state_named("soul_soil")?)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: -5, y: 64, z: 0 }, state_named("blue_ice")?)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: -4, y: 64, z: 0 }, flowing_lava)
            .map_err(|e| format!("{e:?}"))?;
        assert!(FlowingFluidSimulator::check_fluid_interactions(
            &mut world,
            &mut entities,
            BlockPos { x: -4, y: 64, z: 0 },
            &mut out
        ));
        assert_eq!(
            world
                .get_block(BlockPos { x: -4, y: 64, z: 0 })
                .map_err(|e| format!("{e:?}"))?,
            state_named("basalt")?
        );

        // Lava dimension parameters: Nether fast lava delay=10, slope=4, drop=1 vs Overworld 30/2/2
        assert_eq!(FluidFamily::Lava.tick_delay(DimensionId::Nether), 10);
        assert_eq!(
            FluidFamily::Lava.slope_find_distance(DimensionId::Nether),
            4
        );
        assert_eq!(FluidFamily::Lava.drop_off(DimensionId::Nether), 1);
        assert_eq!(FluidFamily::Lava.tick_delay(DimensionId::Overworld), 30);
        assert_eq!(
            FluidFamily::Lava.slope_find_distance(DimensionId::Overworld),
            2
        );
        assert_eq!(FluidFamily::Lava.drop_off(DimensionId::Overworld), 2);
        Ok(())
    }

    #[test]
    fn water_washes_away_torches_and_waterlogs_slabs_and_buckets_work() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut queue = FluidTickQueue::new();
        let stone = state_named("stone")?;
        world.fill_floor(63, stone);

        // Place torch next to water source -> washed away and dropped as item
        let torch = state_named("torch")?;
        let water_src = FluidState::source(FluidFamily::Water, false).to_block_state();
        world
            .set_block(BlockPos { x: 0, y: 64, z: 0 }, water_src)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(BlockPos { x: 1, y: 64, z: 0 }, torch)
            .map_err(|e| format!("{e:?}"))?;
        queue.schedule(BlockPos { x: 0, y: 64, z: 0 }, FluidId::WATER, 5, 0, 0);
        let out = FlowingFluidSimulator::step_fluid_ticks(
            &mut world,
            &mut entities,
            &mut queue,
            5,
            FluidRuleConfig::default(),
        );
        let torch_item = item_named("torch")?;
        assert!(out.washed_drops >= 1);
        assert!(
            entities
                .items
                .iter()
                .any(|&(_, item, _)| item == torch_item)
        );

        // Use water bucket on oak_slab -> waterlogs it!
        let slab = state_named("oak_slab")?;
        let slab_pos = BlockPos { x: 4, y: 64, z: 4 };
        world
            .set_block(slab_pos, slab)
            .map_err(|e| format!("{e:?}"))?;
        let water_bucket = item_named("water_bucket")?;
        let empty_bucket = item_named("bucket")?;
        let res = use_bucket(
            &mut world,
            &mut entities,
            &mut queue,
            water_bucket,
            slab_pos,
            CardinalDirection::Up,
            false,
            10,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(res.success);
        assert_eq!(res.result_item, empty_bucket);
        let after_slab = world.get_block(slab_pos).map_err(|e| format!("{e:?}"))?;
        assert!(is_waterlogged(after_slab));

        // Pick water back up from waterlogged slab
        let pick = use_bucket(
            &mut world,
            &mut entities,
            &mut queue,
            empty_bucket,
            slab_pos,
            CardinalDirection::Up,
            false,
            11,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(pick.success);
        assert_eq!(pick.result_item, water_bucket);
        assert!(!is_waterlogged(
            world.get_block(slab_pos).map_err(|e| format!("{e:?}"))?
        ));

        // Aquatic mob bucket spawns mob + places water
        let axolotl_bucket = item_named("axolotl_bucket")?;
        let mob_pos = BlockPos { x: 6, y: 63, z: 6 };
        let mob_res = use_bucket(
            &mut world,
            &mut entities,
            &mut queue,
            axolotl_bucket,
            mob_pos,
            CardinalDirection::Up,
            false,
            12,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(mob_res.success);
        assert_eq!(mob_res.spawned_mob, Some(AquaticBucketMob::Axolotl));
        assert_eq!(mob_res.result_item, empty_bucket);

        // Nether water bucket evaporates with sound & particle event!
        let mut nether = TestWorld::new(DimensionId::Nether);
        nether.fill_floor(63, stone);
        let evap = use_bucket(
            &mut nether,
            &mut entities,
            &mut queue,
            water_bucket,
            BlockPos { x: 0, y: 63, z: 0 },
            CardinalDirection::Up,
            false,
            20,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(evap.success);
        assert!(evap.evaporated);
        assert_eq!(evap.result_item, empty_bucket);
        assert!(
            entities
                .level_events
                .iter()
                .any(|&(_, ev, _)| ev == LEVEL_EVENT_WATER_EVAPORATING)
        );
        assert!(
            entities
                .sounds
                .iter()
                .any(|&(_, sid, _, _)| sid == SOUND_FIRE_EXTINGUISH)
        );
        Ok(())
    }

    #[test]
    fn tick_queue_respects_65536_bound() {
        let mut queue = FluidTickQueue::new();
        for i in 0..(MAX_SCHEDULED_TICKS_PER_TICK + 100) {
            let pos = BlockPos {
                x: i as i32,
                y: 64,
                z: 0,
            };
            let ok = queue.schedule(pos, FluidId::WATER, 1, 0, 0);
            if i < MAX_SCHEDULED_TICKS_PER_TICK {
                assert!(ok);
            } else {
                assert!(!ok);
            }
        }
        assert_eq!(queue.len(), MAX_SCHEDULED_TICKS_PER_TICK);
    }

    #[test]
    fn removing_water_source_drains_downstream_stream() -> Result<(), String> {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut queue = FluidTickQueue::new();
        let stone = state_named("stone")?;
        world.fill_floor(63, stone);

        // Build a 1-wide trough so water spreads only along +X from x=0
        for x in -1..=9 {
            world
                .set_block(BlockPos { x, y: 64, z: -1 }, stone)
                .map_err(|e| format!("{e:?}"))?;
            world
                .set_block(BlockPos { x, y: 64, z: 1 }, stone)
                .map_err(|e| format!("{e:?}"))?;
        }
        world
            .set_block(BlockPos { x: -1, y: 64, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;

        let src_pos = BlockPos { x: 0, y: 64, z: 0 };
        let water_bucket = item_named("water_bucket")?;
        let empty_bucket = item_named("bucket")?;
        let place = use_bucket(
            &mut world,
            &mut entities,
            &mut queue,
            water_bucket,
            BlockPos { x: 0, y: 63, z: 0 },
            CardinalDirection::Up,
            false,
            0,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(place.success);

        for t in 1..=60 {
            world.tick = t;
            FlowingFluidSimulator::step_fluid_ticks(
                &mut world,
                &mut entities,
                &mut queue,
                t,
                FluidRuleConfig::default(),
            );
        }
        // Stream should have spread all the way to x=7 (level 1)
        assert!(
            !FluidState::from_block_state(
                world
                    .get_block(BlockPos { x: 7, y: 64, z: 0 })
                    .map_err(|e| format!("{e:?}"))?
            )
            .is_empty()
        );

        // Pick up the source block with an empty bucket and step until drained
        let pickup = use_bucket(
            &mut world,
            &mut entities,
            &mut queue,
            empty_bucket,
            src_pos,
            CardinalDirection::Up,
            false,
            61,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(pickup.success);

        for t in 62..=180 {
            world.tick = t;
            FlowingFluidSimulator::step_fluid_ticks(
                &mut world,
                &mut entities,
                &mut queue,
                t,
                FluidRuleConfig::default(),
            );
        }

        for x in 0..=7 {
            let st = world
                .get_block(BlockPos { x, y: 64, z: 0 })
                .map_err(|e| format!("{e:?}"))?;
            assert!(
                FluidState::from_block_state(st).is_empty(),
                "expected air at x={x}, got {st:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn min_y_fluid_spreads_horizontally_and_water_bucket_on_lava_solidifies() -> Result<(), String>
    {
        let mut world = TestWorld::new(DimensionId::Overworld);
        let mut entities = TestEntities::default();
        let mut queue = FluidTickQueue::new();
        let min_y = world.geometry().min_y;
        let water_src = FluidState::source(FluidFamily::Water, false).to_block_state();
        world
            .set_block(
                BlockPos {
                    x: 0,
                    y: min_y,
                    z: 0,
                },
                water_src,
            )
            .map_err(|e| format!("{e:?}"))?;
        queue.schedule(
            BlockPos {
                x: 0,
                y: min_y,
                z: 0,
            },
            FluidId::WATER,
            5,
            0,
            0,
        );

        for t in 1..=20 {
            world.tick = t;
            FlowingFluidSimulator::step_fluid_ticks(
                &mut world,
                &mut entities,
                &mut queue,
                t,
                FluidRuleConfig::default(),
            );
        }
        let east = world
            .get_block(BlockPos {
                x: 1,
                y: min_y,
                z: 0,
            })
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            FluidState::from_block_state(east).family(),
            Some(FluidFamily::Water)
        );

        // Water bucket onto lava source -> obsidian; onto flowing lava -> cobblestone
        let stone = state_named("stone")?;
        world.fill_floor(63, stone);
        let lava_src = FluidState::source(FluidFamily::Lava, false).to_block_state();
        let lava_flow = FluidState::flowing(FluidFamily::Lava, 2, false).to_block_state();
        let src_pos = BlockPos { x: 2, y: 64, z: 2 };
        let flow_pos = BlockPos { x: 5, y: 64, z: 2 };
        world
            .set_block(src_pos, lava_src)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(flow_pos, lava_flow)
            .map_err(|e| format!("{e:?}"))?;
        let water_bucket = item_named("water_bucket")?;
        let empty_bucket = item_named("bucket")?;

        let r1 = use_bucket(
            &mut world,
            &mut entities,
            &mut queue,
            water_bucket,
            BlockPos { x: 2, y: 63, z: 2 },
            CardinalDirection::Up,
            false,
            30,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(r1.success);
        assert_eq!(r1.result_item, empty_bucket);
        assert_eq!(
            world.get_block(src_pos).map_err(|e| format!("{e:?}"))?,
            state_named("obsidian")?
        );

        let r2 = use_bucket(
            &mut world,
            &mut entities,
            &mut queue,
            water_bucket,
            BlockPos { x: 5, y: 63, z: 2 },
            CardinalDirection::Up,
            false,
            31,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(r2.success);
        assert_eq!(
            world.get_block(flow_pos).map_err(|e| format!("{e:?}"))?,
            state_named("cobblestone")?
        );

        // Flowing water contacting low-level flowing lava converts it to cobblestone
        let low_lava_pos = BlockPos { x: -3, y: 64, z: 0 };
        let adj_water_pos = BlockPos { x: -4, y: 64, z: 0 };
        world
            .set_block(low_lava_pos, lava_flow)
            .map_err(|e| format!("{e:?}"))?;
        world
            .set_block(
                adj_water_pos,
                FluidState::flowing(FluidFamily::Water, 5, false).to_block_state(),
            )
            .map_err(|e| format!("{e:?}"))?;
        queue.schedule(adj_water_pos, FluidId::FLOWING_WATER, 1, 31, 0);
        FlowingFluidSimulator::step_fluid_ticks(
            &mut world,
            &mut entities,
            &mut queue,
            32,
            FluidRuleConfig::default(),
        );
        assert_eq!(
            world
                .get_block(low_lava_pos)
                .map_err(|e| format!("{e:?}"))?,
            state_named("cobblestone")?
        );

        // LavaFluid.getSpreadDelay: 4x delay (120 Overworld / 40 Nether) when receding and rng.nextInt(4) != 0
        let lava_old = FluidState::flowing(FluidFamily::Lava, 2, false);
        let lava_new = FluidState::flowing(FluidFamily::Lava, 4, false);
        let pos_c = BlockPos { x: 0, y: 64, z: 0 };
        assert_eq!(
            FlowingFluidSimulator::get_spread_delay(&world, pos_c, lava_old, lava_new, 1),
            120
        );
        assert_eq!(
            FlowingFluidSimulator::get_spread_delay(&world, pos_c, lava_old, lava_new, 0),
            30
        );
        let nether_world = TestWorld::new(DimensionId::Nether);
        assert_eq!(
            FlowingFluidSimulator::get_spread_delay(&nether_world, pos_c, lava_old, lava_new, 2),
            40
        );
        assert_eq!(
            FlowingFluidSimulator::get_spread_delay(&nether_world, pos_c, lava_old, lava_new, 0),
            10
        );

        // SpongeBlock BFS depth <= 6, max 64 absorbed
        let mut sponge_world = TestWorld::new(DimensionId::Overworld);
        let mut sponge_entities = TestEntities::default();
        let sponge_center = BlockPos { x: 0, y: 64, z: 0 };
        sponge_world
            .set_block(sponge_center, state_named("sponge")?)
            .map_err(|e| format!("{e:?}"))?;
        let water_src = FluidState::source(FluidFamily::Water, false).to_block_state();
        for dx in -4..=4 {
            for dz in -4..=4 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                sponge_world
                    .set_block(
                        BlockPos {
                            x: dx,
                            y: 64,
                            z: dz,
                        },
                        water_src,
                    )
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        let absorbed =
            SpongeBlock::try_absorb_water(&mut sponge_world, &mut sponge_entities, sponge_center);
        assert_eq!(absorbed.absorbed_count, 64);
        assert!(absorbed.converted_to_wet);
        assert_eq!(
            sponge_world
                .get_block(sponge_center)
                .map_err(|e| format!("{e:?}"))?,
            state_named("wet_sponge")?
        );

        // WetSpongeBlock dries in Nether and emits levelEvent 2009
        let mut nether_sponge_world = TestWorld::new(DimensionId::Nether);
        let mut nether_entities = TestEntities::default();
        nether_sponge_world
            .set_block(sponge_center, state_named("wet_sponge")?)
            .map_err(|e| format!("{e:?}"))?;
        assert!(WetSpongeBlock::on_place(
            &mut nether_sponge_world,
            &mut nether_entities,
            sponge_center
        ));
        assert_eq!(
            nether_sponge_world
                .get_block(sponge_center)
                .map_err(|e| format!("{e:?}"))?,
            state_named("sponge")?
        );
        assert!(nether_entities.level_events.contains(&(
            sponge_center,
            LEVEL_EVENT_WATER_EVAPORATING,
            0
        )));
        Ok(())
    }
}
