//! Clean-room MC 26.3 redstone signal propagation, scheduled ticks, and component simulation.
//!
//! Implements weak/strong power calculation (`0..=15`), bounded neighbor updating
//! (`MAX_NEIGHBOR_UPDATES = 512`), bounded scheduled redstone ticks
//! (`MAX_REDSTONE_TICKS_PER_TICK = 65_536`), and vanilla MC 26.3 component mechanics:
//! redstone wire, redstone torch (with 8-in-60 burnout), repeater (1..=4 delay & lock),
//! comparator (compare/subtract & container/entity analog fullness), pistons & sticky pistons
//! (`PistonStructureResolver` 12-block limit, slime/honey sticking, quasi-connectivity),
//! observer, dispenser & dropper, hopper (8-tick cooldown), TNT (80-tick fuse + explosion),
//! levers, buttons, pressure plates, doors, trapdoors, fence gates, rails, redstone lamps,
//! daylight detectors, tripwire hooks & tripwire, target blocks, note blocks, bells, and lecterns.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

use ironleaf_model::{
    BlockId, BlockPos, EntityWorldAccess, VanillaBlockState, VanillaItemId, WorldAccess,
    WorldError,
    blocks::{
        self, FLAG_SOLID_BLOCKING, Instrument, PistonBehavior, block_from_name, block_meta,
        default_state, get_property, hardness, is_air, is_replaceable, side_flags, state_flags,
        state_info, state_to_block, with_property,
    },
    items,
};

/// Maximum scheduled redstone ticks processed per world tick.
pub const MAX_REDSTONE_TICKS_PER_TICK: usize = 65_536;
/// Bound pending work separately so one full batch can remain deferred.
pub const MAX_PENDING_REDSTONE_TICKS: usize = 2 * MAX_REDSTONE_TICKS_PER_TICK;
/// Maximum neighbor updates propagated per block mutation batch.
pub const MAX_NEIGHBOR_UPDATES: usize = 512;
/// Maximum blocks a piston can push or pull in a single action.
pub const PISTON_PUSH_LIMIT: usize = 12;
/// Default TNT fuse duration in game ticks.
pub const TNT_FUSE_TICKS: u16 = 80;
/// Maximum primed TNT explosions detonated per tick before excess is deferred.
pub const MAX_EXPLOSIONS_PER_TICK: usize = 16;
/// Default hopper transfer cooldown in game ticks.
pub const HOPPER_TRANSFER_COOLDOWN: u8 = 8;
/// Window in ticks for redstone torch burnout detection.
pub const TORCH_BURNOUT_WINDOW_TICKS: u64 = 60;
/// Maximum toggles within `TORCH_BURNOUT_WINDOW_TICKS` before torch burns out.
pub const TORCH_BURNOUT_MAX_TOGGLES: usize = 8;
/// Ticks before a burned-out redstone torch attempts to relight.
pub const TORCH_BURNOUT_RESTART_DELAY: u32 = 160;
/// Maximum tripwire scan distance between hooks.
pub const TRIPWIRE_MAX_DISTANCE: i32 = 42;
/// Maximum powered/activator rail propagation distance.
pub const POWERED_RAIL_MAX_DISTANCE: u8 = 8;
/// Vanilla MC level event ID emitted when dispensed water evaporates in the Nether.
pub const LEVEL_EVENT_WATER_EVAPORATING: u32 = 2009;

/// Cardinal 3D directions matching MC `Direction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Direction {
    Down,
    Up,
    #[default]
    North,
    South,
    West,
    East,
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

    /// All six directions in `Direction.values()` order.
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

    /// Horizontal cardinal directions.
    pub const HORIZONTAL: [Self; 4] = [Self::North, Self::South, Self::West, Self::East];

    #[inline]
    pub const fn offset(self, pos: BlockPos) -> BlockPos {
        self.offset_by(pos, 1)
    }

    #[inline]
    pub const fn offset_by(self, pos: BlockPos, n: i32) -> BlockPos {
        match self {
            Self::Down => BlockPos {
                x: pos.x,
                y: pos.y - n,
                z: pos.z,
            },
            Self::Up => BlockPos {
                x: pos.x,
                y: pos.y + n,
                z: pos.z,
            },
            Self::North => BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z - n,
            },
            Self::South => BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z + n,
            },
            Self::West => BlockPos {
                x: pos.x - n,
                y: pos.y,
                z: pos.z,
            },
            Self::East => BlockPos {
                x: pos.x + n,
                y: pos.y,
                z: pos.z,
            },
        }
    }

    #[inline]
    pub const fn step(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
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
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::North | Self::South | Self::West | Self::East)
    }

    #[inline]
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Down | Self::Up)
    }

    #[inline]
    pub const fn same_axis(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Down | Self::Up, Self::Down | Self::Up)
                | (Self::North | Self::South, Self::North | Self::South)
                | (Self::West | Self::East, Self::West | Self::East)
        )
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    #[inline]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "down" => Some(Self::Down),
            "up" => Some(Self::Up),
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            _ => None,
        }
    }

    #[inline]
    pub const fn side_flag_bit(self) -> u8 {
        match self {
            Self::Down => 0x01,
            Self::Up => 0x02,
            Self::North => 0x04,
            Self::South => 0x08,
            Self::West => 0x10,
            Self::East => 0x20,
        }
    }

    #[inline]
    pub const fn to_3d_data_value(self) -> u8 {
        match self {
            Self::Down => 0,
            Self::Up => 1,
            Self::North => 2,
            Self::South => 3,
            Self::West => 4,
            Self::East => 5,
        }
    }

    #[inline]
    pub const fn from_3d_data_value(val: u8) -> Self {
        match val & 7 {
            0 => Self::Down,
            1 => Self::Up,
            2 => Self::North,
            3 => Self::South,
            4 => Self::West,
            _ => Self::East,
        }
    }
}

/// Priority ordering matching MC `TickPriority`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum RedstoneTickPriority {
    ExtremelyHigh = -3,
    VeryHigh = -2,
    High = -1,
    #[default]
    Normal = 0,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ScheduledTick {
    target_tick: u64,
    priority: RedstoneTickPriority,
    seq: u64,
    pos: BlockPos,
    block: BlockId,
}

impl Ord for ScheduledTick {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse order for BinaryHeap (min-heap on target_tick, then priority, then seq).
        other
            .target_tick
            .cmp(&self.target_tick)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for ScheduledTick {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PendingBlockEvent {
    pos: BlockPos,
    block: BlockId,
    event_id: u8,
    param: u8,
}

/// Active primed TNT entity tracked by the redstone/explosion subsystem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrimedTntState {
    pub id: u64,
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub fuse: u16,
}

/// Projectile entity spawned by a dispenser (`DispenserBlock.dispenseFrom`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DispensedProjectile {
    pub origin: StackOrigin,
    pub id: u64,
    pub item: VanillaItemId,
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub direction: Direction,
    pub power: f32,
    pub uncertainty: f32,
    pub level_event: u32,
}

/// Active moving block (`moving_piston`) tracked during a 2-tick piston stroke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovingPistonState {
    pub pos: BlockPos,
    pub moved_state: VanillaBlockState,
    pub direction: Direction,
    pub extending: bool,
    pub is_source_piston: bool,
    pub progress: f32,
}

/// Container inventory slot (`(item_id, count)`).
pub type ContainerSlot = Option<(VanillaItemId, u8)>;

/// In-memory container contents for dispensers, droppers, hoppers, chests, etc.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContainerState {
    pub slots: Vec<ContainerSlot>,
}

impl ContainerState {
    pub fn with_size(size: usize) -> Self {
        Self {
            slots: vec![None; size],
        }
    }

    pub fn comparator_signal(&self) -> u8 {
        container_comparator_signal(&self.slots)
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| matches!(s, None | Some((_, 0))))
    }

    pub fn is_full(&self) -> bool {
        self.slots.iter().all(|slot| match slot {
            None => false,
            Some((id, count)) => *count >= items::max_stack_size(*id),
        })
    }
}

/// Lectern book state for comparator output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LecternData {
    pub has_book: bool,
    pub page: u16,
    pub total_pages: u16,
}

impl LecternData {
    /// Vanilla MC `LecternBlockEntity.getRedstoneSignal()` (`1..=15` when book present).
    pub fn comparator_signal(self) -> u8 {
        if !self.has_book {
            return 0;
        }
        if self.total_pages <= 1 {
            return 15;
        }
        let max_page = self.total_pages.saturating_sub(1);
        let clamped_page = self.page.min(max_page);
        let progress = f64::from(clamped_page) / f64::from(max_page);
        ((progress * 14.0).floor() as u8).saturating_add(1).min(15)
    }
}

/// Registered item frame state for comparator rear-wall detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemFrameInfo {
    pub pos: BlockPos,
    pub facing: Direction,
    pub item: Option<VanillaItemId>,
    pub rotation: u8,
}

impl ItemFrameInfo {
    /// Vanilla MC `ItemFrame.getAnalogOutput()`: `0` if empty, `1 + (rotation % 8)` if holding an item.
    pub fn analog_output(self) -> u8 {
        if self.item.is_some() {
            1 + (self.rotation % 8)
        } else {
            0
        }
    }
}

/// Projectile impact metadata for target blocks and TNT ignition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectileHit {
    pub hit_pos: BlockPos,
    pub hit_face: Direction,
    pub hit_location: [f64; 3],
    pub is_arrow: bool,
    pub is_on_fire: bool,
}

/// Dispenser execution outcome recorded for observers and integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispenserAction {
    ItemDropped {
        pos: BlockPos,
        item: VanillaItemId,
        count: u8,
    },
    ItemTransferred {
        from: BlockPos,
        to: BlockPos,
        item: VanillaItemId,
    },
    ProjectileFired {
        pos: BlockPos,
        direction: Direction,
        item: VanillaItemId,
    },
    FluidPlaced {
        target: BlockPos,
        state: VanillaBlockState,
    },
    FluidPickedUp {
        target: BlockPos,
        filled_bucket: VanillaItemId,
    },
    TntDispensed {
        target: BlockPos,
    },
    FireStarted {
        target: BlockPos,
    },
    BoneMealApplied {
        target: BlockPos,
    },
    FailedEmpty {
        pos: BlockPos,
    },
}

/// Observable simulation events emitted by `RedstoneEngine`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RedstoneEvent {
    TorchBurnout {
        pos: BlockPos,
    },
    PistonExtended {
        pos: BlockPos,
        direction: Direction,
        moved_blocks: usize,
    },
    PistonRetracted {
        pos: BlockPos,
        direction: Direction,
        pulled_blocks: usize,
    },
    NotePlayed {
        pos: BlockPos,
        instrument: Instrument,
        note: u8,
        pitch: f32,
    },
    BellRung {
        pos: BlockPos,
        direction: Direction,
    },
    TntPrimed {
        id: u64,
        pos: BlockPos,
        fuse: u16,
    },
    TntExploded {
        id: u64,
        pos: [f64; 3],
    },
    HopperTransferred {
        pos: BlockPos,
        pushed: bool,
        pulled: bool,
    },
}

/// Per-step execution statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RedstoneStepStats {
    pub scheduled_ticks_run: usize,
    pub neighbor_updates_run: usize,
    pub block_events_run: usize,
    pub ticks_truncated: bool,
    pub updates_truncated: bool,
}

/// Resolved piston push/pull plan.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PistonPlan {
    pub push_direction: Direction,
    pub to_push: Vec<BlockPos>,
    pub to_destroy: Vec<BlockPos>,
}

#[derive(Debug, Clone, Copy)]
struct TorchToggle {
    pos: BlockPos,
    when: u64,
}

#[derive(Default)]
struct NeighborQueue {
    queue: VecDeque<(BlockPos, Option<Direction>)>,
    queued: HashSet<(BlockPos, Option<Direction>)>,
}

impl NeighborQueue {
    #[inline]
    fn new() -> Self {
        Self::default()
    }

    #[inline]
    fn push_back(&mut self, item: (BlockPos, Option<Direction>)) {
        if self.queued.insert(item) {
            self.queue.push_back(item);
        }
    }

    #[inline]
    fn pop_front(&mut self) -> Option<(BlockPos, Option<Direction>)> {
        let item = self.queue.pop_front()?;
        self.queued.remove(&item);
        Some(item)
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

/// Origin of a component-bearing stack in the host's pre-tick snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackOrigin {
    Slot(BlockPos, usize),
    Ground(i32),
    Recipe(usize),
}

#[derive(Debug, Clone, Copy)]
struct GroundItem {
    components: bool,
    id: Option<i32>,
    pos: BlockPos,
    item: VanillaItemId,
    count: u8,
}

struct RedstoneBlockIds {
    redstone_wire: BlockId,
    redstone_torch: BlockId,
    redstone_wall_torch: BlockId,
    repeater: BlockId,
    comparator: BlockId,
    piston: BlockId,
    sticky_piston: BlockId,
    piston_head: BlockId,
    moving_piston: BlockId,
    slime_block: BlockId,
    honey_block: BlockId,
    observer: BlockId,
    dispenser: BlockId,
    dropper: BlockId,
    hopper: BlockId,
    tnt: BlockId,
    redstone_lamp: BlockId,
    redstone_block: BlockId,
    daylight_detector: BlockId,
    tripwire_hook: BlockId,
    tripwire: BlockId,
    target: BlockId,
    note_block: BlockId,
    bell: BlockId,
    lectern: BlockId,
    lever: BlockId,
    rail: BlockId,
    powered_rail: BlockId,
    detector_rail: BlockId,
    activator_rail: BlockId,
    trapped_chest: BlockId,
    chest: BlockId,
    barrel: BlockId,
    furnace: BlockId,
    blast_furnace: BlockId,
    smoker: BlockId,
    composter: BlockId,
    cauldron: BlockId,
    water_cauldron: BlockId,
    lava_cauldron: BlockId,
    powder_snow_cauldron: BlockId,
    chiseled_bookshelf: BlockId,
    end_portal_frame: BlockId,
    cake: BlockId,
    beehive: BlockId,
    bee_nest: BlockId,
    respawn_anchor: BlockId,
    decorated_pot: BlockId,
    jukebox: BlockId,
    crafter: BlockId,
    lightning_rod: BlockId,
    sculk_sensor: BlockId,
    calibrated_sculk_sensor: BlockId,
    fire: BlockId,
    soul_fire: BlockId,
    lava: BlockId,
    obsidian: BlockId,
    stone_button: BlockId,
    polished_blackstone_button: BlockId,
    light_weighted_pressure_plate: BlockId,
    heavy_weighted_pressure_plate: BlockId,
    iron_door: BlockId,
    iron_trapdoor: BlockId,
    copper_bulb: BlockId,
    exposed_copper_bulb: BlockId,
    weathered_copper_bulb: BlockId,
    oxidized_copper_bulb: BlockId,
    waxed_copper_bulb: BlockId,
    waxed_exposed_copper_bulb: BlockId,
    waxed_weathered_copper_bulb: BlockId,
    waxed_oxidized_copper_bulb: BlockId,
}

static BLOCK_IDS: OnceLock<RedstoneBlockIds> = OnceLock::new();

fn block_ids() -> &'static RedstoneBlockIds {
    BLOCK_IDS.get_or_init(|| {
        let lookup = |name: &str| block_from_name(name).unwrap_or(BlockId::AIR);
        RedstoneBlockIds {
            redstone_wire: lookup("redstone_wire"),
            redstone_torch: lookup("redstone_torch"),
            redstone_wall_torch: lookup("redstone_wall_torch"),
            repeater: lookup("repeater"),
            comparator: lookup("comparator"),
            piston: lookup("piston"),
            sticky_piston: lookup("sticky_piston"),
            piston_head: lookup("piston_head"),
            moving_piston: lookup("moving_piston"),
            slime_block: lookup("slime_block"),
            honey_block: lookup("honey_block"),
            observer: lookup("observer"),
            dispenser: lookup("dispenser"),
            dropper: lookup("dropper"),
            hopper: lookup("hopper"),
            tnt: lookup("tnt"),
            redstone_lamp: lookup("redstone_lamp"),
            redstone_block: lookup("redstone_block"),
            daylight_detector: lookup("daylight_detector"),
            tripwire_hook: lookup("tripwire_hook"),
            tripwire: lookup("tripwire"),
            target: lookup("target"),
            note_block: lookup("note_block"),
            bell: lookup("bell"),
            lectern: lookup("lectern"),
            lever: lookup("lever"),
            rail: lookup("rail"),
            powered_rail: lookup("powered_rail"),
            detector_rail: lookup("detector_rail"),
            activator_rail: lookup("activator_rail"),
            trapped_chest: lookup("trapped_chest"),
            chest: lookup("chest"),
            barrel: lookup("barrel"),
            furnace: lookup("furnace"),
            blast_furnace: lookup("blast_furnace"),
            smoker: lookup("smoker"),
            composter: lookup("composter"),
            cauldron: lookup("cauldron"),
            water_cauldron: lookup("water_cauldron"),
            lava_cauldron: lookup("lava_cauldron"),
            powder_snow_cauldron: lookup("powder_snow_cauldron"),
            chiseled_bookshelf: lookup("chiseled_bookshelf"),
            end_portal_frame: lookup("end_portal_frame"),
            cake: lookup("cake"),
            beehive: lookup("beehive"),
            bee_nest: lookup("bee_nest"),
            respawn_anchor: lookup("respawn_anchor"),
            decorated_pot: lookup("decorated_pot"),
            jukebox: lookup("jukebox"),
            crafter: lookup("crafter"),
            lightning_rod: lookup("lightning_rod"),
            sculk_sensor: lookup("sculk_sensor"),
            calibrated_sculk_sensor: lookup("calibrated_sculk_sensor"),
            fire: lookup("fire"),
            soul_fire: lookup("soul_fire"),
            lava: lookup("lava"),
            obsidian: lookup("obsidian"),
            stone_button: lookup("stone_button"),
            polished_blackstone_button: lookup("polished_blackstone_button"),
            light_weighted_pressure_plate: lookup("light_weighted_pressure_plate"),
            heavy_weighted_pressure_plate: lookup("heavy_weighted_pressure_plate"),
            iron_door: lookup("iron_door"),
            iron_trapdoor: lookup("iron_trapdoor"),
            copper_bulb: lookup("copper_bulb"),
            exposed_copper_bulb: lookup("exposed_copper_bulb"),
            weathered_copper_bulb: lookup("weathered_copper_bulb"),
            oxidized_copper_bulb: lookup("oxidized_copper_bulb"),
            waxed_copper_bulb: lookup("waxed_copper_bulb"),
            waxed_exposed_copper_bulb: lookup("waxed_exposed_copper_bulb"),
            waxed_weathered_copper_bulb: lookup("waxed_weathered_copper_bulb"),
            waxed_oxidized_copper_bulb: lookup("waxed_oxidized_copper_bulb"),
        }
    })
}

struct RedstoneItemIds {
    tnt: Option<VanillaItemId>,
    flint_and_steel: Option<VanillaItemId>,
    bone_meal: Option<VanillaItemId>,
    arrow: Option<VanillaItemId>,
    tipped_arrow: Option<VanillaItemId>,
    spectral_arrow: Option<VanillaItemId>,
    fire_charge: Option<VanillaItemId>,
    wind_charge: Option<VanillaItemId>,
    snowball: Option<VanillaItemId>,
    egg: Option<VanillaItemId>,
    blue_egg: Option<VanillaItemId>,
    brown_egg: Option<VanillaItemId>,
    splash_potion: Option<VanillaItemId>,
    lingering_potion: Option<VanillaItemId>,
    experience_bottle: Option<VanillaItemId>,
    firework_rocket: Option<VanillaItemId>,
}

static ITEM_IDS: OnceLock<RedstoneItemIds> = OnceLock::new();

fn item_ids() -> &'static RedstoneItemIds {
    ITEM_IDS.get_or_init(|| RedstoneItemIds {
        tnt: items::item_from_name("tnt"),
        flint_and_steel: items::item_from_name("flint_and_steel"),
        bone_meal: items::item_from_name("bone_meal"),
        arrow: items::item_from_name("arrow"),
        tipped_arrow: items::item_from_name("tipped_arrow"),
        spectral_arrow: items::item_from_name("spectral_arrow"),
        fire_charge: items::item_from_name("fire_charge"),
        wind_charge: items::item_from_name("wind_charge"),
        snowball: items::item_from_name("snowball"),
        egg: items::item_from_name("egg"),
        blue_egg: items::item_from_name("blue_egg"),
        brown_egg: items::item_from_name("brown_egg"),
        splash_potion: items::item_from_name("splash_potion"),
        lingering_potion: items::item_from_name("lingering_potion"),
        experience_bottle: items::item_from_name("experience_bottle"),
        firework_rocket: items::item_from_name("firework_rocket"),
    })
}

#[inline]
fn is_copper_bulb_id(bid: BlockId) -> bool {
    let ids = block_ids();
    bid == ids.copper_bulb
        || bid == ids.exposed_copper_bulb
        || bid == ids.weathered_copper_bulb
        || bid == ids.oxidized_copper_bulb
        || bid == ids.waxed_copper_bulb
        || bid == ids.waxed_exposed_copper_bulb
        || bid == ids.waxed_weathered_copper_bulb
        || bid == ids.waxed_oxidized_copper_bulb
}

/// Vanilla `CopperBulbBlock` (`CopperBulbBlock.java:29-72`): rising-edge `LIT` toggle and `15`/`0` analog output.
pub struct CopperBulbBlock;

impl CopperBulbBlock {
    #[inline]
    pub fn analog_output(state: VanillaBlockState) -> u8 {
        if get_bool_prop(state, "lit") { 15 } else { 0 }
    }

    pub fn check_and_flip(
        engine: &RedstoneEngine,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(false);
        };
        if !is_copper_bulb_id(bid) {
            return Ok(false);
        }
        let signal = engine.has_neighbor_signal(world, pos);
        let powered = get_bool_prop(state, "powered");
        if signal == powered {
            return Ok(false);
        }
        let mut next = state;
        if !powered {
            next = set_bool_prop(next, "lit", !get_bool_prop(state, "lit"));
        }
        next = set_bool_prop(next, "powered", signal);
        world.set_block(pos, next)?;
        Ok(true)
    }
}

#[inline]
fn block_name(bid: BlockId) -> &'static str {
    block_meta(bid).map_or("air", |m| m.name)
}

#[inline]
fn is_button_id(bid: BlockId) -> bool {
    block_name(bid).ends_with("_button")
}

#[inline]
fn button_press_ticks(bid: BlockId) -> u32 {
    let ids = block_ids();
    if bid == ids.stone_button || bid == ids.polished_blackstone_button {
        20
    } else {
        30
    }
}

#[inline]
fn is_pressure_plate_id(bid: BlockId) -> bool {
    block_name(bid).ends_with("_pressure_plate")
}

#[inline]
fn pressure_plate_ticks(bid: BlockId) -> u32 {
    let ids = block_ids();
    if bid == ids.light_weighted_pressure_plate || bid == ids.heavy_weighted_pressure_plate {
        10
    } else {
        20
    }
}

#[inline]
fn is_door_id(bid: BlockId) -> bool {
    block_name(bid).ends_with("_door")
}

#[inline]
fn is_trapdoor_id(bid: BlockId) -> bool {
    block_name(bid).ends_with("_trapdoor")
}

#[inline]
fn is_fence_gate_id(bid: BlockId) -> bool {
    block_name(bid).ends_with("_fence_gate")
}

#[inline]
fn is_diode_id(bid: BlockId) -> bool {
    let ids = block_ids();
    bid == ids.repeater || bid == ids.comparator
}

#[inline]
fn is_piston_id(bid: BlockId) -> bool {
    let ids = block_ids();
    bid == ids.piston || bid == ids.sticky_piston
}

#[inline]
fn is_rail_id(bid: BlockId) -> bool {
    let ids = block_ids();
    bid == ids.rail
        || bid == ids.powered_rail
        || bid == ids.detector_rail
        || bid == ids.activator_rail
}

#[inline]
fn is_container_block_id(bid: BlockId) -> bool {
    let ids = block_ids();
    let name = block_name(bid);
    bid == ids.chest
        || bid == ids.trapped_chest
        || name == "brewing_stand"
        || bid == ids.barrel
        || bid == ids.hopper
        || bid == ids.dispenser
        || bid == ids.dropper
        || bid == ids.furnace
        || bid == ids.blast_furnace
        || bid == ids.smoker
        || bid == ids.crafter
        || name.ends_with("shulker_box")
        || name.ends_with("copper_chest")
}

#[inline]
fn is_block_entity_block(bid: BlockId) -> bool {
    let ids = block_ids();
    let name = block_name(bid);
    is_container_block_id(bid)
        || bid == ids.comparator
        || bid == ids.daylight_detector
        || bid == ids.lectern
        || bid == ids.bell
        || bid == ids.jukebox
        || bid == ids.chiseled_bookshelf
        || bid == ids.decorated_pot
        || bid == ids.beehive
        || bid == ids.bee_nest
        || bid == ids.sculk_sensor
        || bid == ids.calibrated_sculk_sensor
        || bid == ids.moving_piston
        || name.ends_with("_sign")
        || name.ends_with("_banner")
        || name.ends_with("command_block")
        || matches!(
            name,
            "enchanting_table"
                | "ender_chest"
                | "beacon"
                | "mob_spawner"
                | "brewing_stand"
                | "conduit"
                | "campfire"
                | "soul_campfire"
                | "structure_block"
                | "jigsaw"
                | "end_portal"
                | "end_gateway"
                | "trial_spawner"
                | "vault"
                | "creaking_heart"
        )
}

#[inline]
fn get_bool_prop(state: VanillaBlockState, prop: &str) -> bool {
    get_property(state, prop) == Some("true")
}

#[inline]
fn get_u8_prop(state: VanillaBlockState, prop: &str) -> u8 {
    get_property(state, prop)
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0)
}

#[inline]
fn set_bool_prop(state: VanillaBlockState, prop: &str, val: bool) -> VanillaBlockState {
    with_property(state, prop, if val { "true" } else { "false" }).unwrap_or(state)
}

#[inline]
fn set_u8_prop(state: VanillaBlockState, prop: &str, val: u8) -> VanillaBlockState {
    let buf = match val {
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
        _ => return state,
    };
    with_property(state, prop, buf).unwrap_or(state)
}

#[inline]
fn state_facing(state: VanillaBlockState) -> Option<Direction> {
    get_property(state, "facing").and_then(Direction::from_name)
}

#[inline]
fn face_attached_connected_dir(state: VanillaBlockState) -> Option<Direction> {
    match get_property(state, "face")? {
        "ceiling" => Some(Direction::Down),
        "floor" => Some(Direction::Up),
        _ => state_facing(state),
    }
}

/// Returns `true` if `state` is a redstone-conducting full opaque block (`isRedstoneConductor`).
#[inline]
pub fn is_redstone_conductor(state: VanillaBlockState) -> bool {
    (state_flags(state) & FLAG_SOLID_BLOCKING) != 0
}

/// Returns `true` if the given `dir` face of `state` is full/sturdy (`isFaceSturdy`).
#[inline]
pub fn is_face_sturdy(state: VanillaBlockState, dir: Direction) -> bool {
    !is_air(state) && (side_flags(state) & dir.side_flag_bit()) != 0
}

/// Returns `true` if `state` can be a redstone power source (`isSignalSource`).
#[inline]
pub fn is_signal_source(state: VanillaBlockState) -> bool {
    let Some(bid) = state_to_block(state) else {
        return false;
    };
    let ids = block_ids();
    bid == ids.redstone_wire
        || bid == ids.redstone_torch
        || bid == ids.redstone_wall_torch
        || bid == ids.repeater
        || bid == ids.comparator
        || bid == ids.redstone_block
        || bid == ids.observer
        || bid == ids.daylight_detector
        || bid == ids.tripwire_hook
        || bid == ids.target
        || bid == ids.lectern
        || bid == ids.detector_rail
        || bid == ids.trapped_chest
        || bid == ids.lightning_rod
        || bid == ids.sculk_sensor
        || bid == ids.calibrated_sculk_sensor
        || bid == ids.lever
        || is_button_id(bid)
        || is_pressure_plate_id(bid)
}

/// Computes vanilla MC `AbstractContainerMenu.getRedstoneSignalFromContainer` fullness `0..=15`.
pub fn container_comparator_signal(slots: &[ContainerSlot]) -> u8 {
    if slots.is_empty() {
        return 0;
    }
    let mut fullness = 0.0_f32;
    let mut non_empty = 0_usize;
    for slot in slots {
        if let Some((item_id, count)) = *slot
            && count > 0
        {
            let max_stack = f32::from(items::max_stack_size(item_id).max(1));
            fullness += f32::from(count).min(max_stack) / max_stack;
            non_empty += 1;
        }
    }
    if non_empty == 0 {
        return 0;
    }
    let avg = fullness / (slots.len() as f32);
    let signal = (avg * 14.0).floor() as u8 + 1;
    signal.min(15)
}

/// Deterministic piston push/pull structure resolver matching MC `PistonStructureResolver`.
pub struct PistonStructureResolver;

impl PistonStructureResolver {
    /// Checks whether a block at `pos` with `state` can be moved in `direction`.
    pub fn is_pushable(
        world: &dyn WorldAccess,
        state: VanillaBlockState,
        pos: BlockPos,
        direction: Direction,
        allow_destroyable: bool,
        connection_direction: Direction,
    ) -> bool {
        let geom = world.geometry();
        if !geom.contains_y(pos.y) {
            return false;
        }
        if is_air(state) {
            return true;
        }
        if direction == Direction::Down && pos.y == geom.min_y {
            return false;
        }
        if direction == Direction::Up && pos.y == geom.max_y() - 1 {
            return false;
        }
        let Some(bid) = state_to_block(state) else {
            return false;
        };
        let ids = block_ids();
        if is_piston_id(bid) {
            if get_bool_prop(state, "extended") {
                return false;
            }
            return true;
        }
        if hardness(state) < 0.0 {
            return false;
        }
        match blocks::piston_behavior(state) {
            PistonBehavior::Immoveable => return false,
            PistonBehavior::Popped => return allow_destroyable,
            PistonBehavior::Push => return direction == connection_direction,
            PistonBehavior::PushPull => {}
        }
        // Bedrock/end portals/etc. already handled via hardness < 0 / Immoveable.
        if bid == ids.obsidian
            || bid == ids.crying_obsidian_fallback()
            || is_block_entity_block(bid)
        {
            return false;
        }
        true
    }

    #[inline]
    fn is_sticky(state: VanillaBlockState) -> bool {
        let Some(bid) = state_to_block(state) else {
            return false;
        };
        let ids = block_ids();
        bid == ids.slime_block || bid == ids.honey_block
    }

    #[inline]
    fn can_stick_to_each_other(s1: VanillaBlockState, s2: VanillaBlockState) -> bool {
        let Some(b1) = state_to_block(s1) else {
            return false;
        };
        let Some(b2) = state_to_block(s2) else {
            return false;
        };
        let ids = block_ids();
        if (b1 == ids.honey_block && b2 == ids.slime_block)
            || (b1 == ids.slime_block && b2 == ids.honey_block)
        {
            return false;
        }
        Self::is_sticky(s1) || Self::is_sticky(s2)
    }

    /// Resolves the set of blocks pushed (`to_push`) and destroyed (`to_destroy`).
    /// Returns `None` if blocked or over the 12-block push limit.
    pub fn resolve(
        world: &dyn WorldAccess,
        piston_pos: BlockPos,
        piston_direction: Direction,
        extending: bool,
    ) -> Option<PistonPlan> {
        let (push_direction, start_pos) = if extending {
            (piston_direction, piston_direction.offset(piston_pos))
        } else {
            (
                piston_direction.opposite(),
                piston_direction.offset_by(piston_pos, 2),
            )
        };

        let mut plan = PistonPlan {
            push_direction,
            to_push: Vec::new(),
            to_destroy: Vec::new(),
        };

        let next_state = world.get_block(start_pos).unwrap_or(VanillaBlockState::AIR);
        if !Self::is_pushable(
            world,
            next_state,
            start_pos,
            push_direction,
            false,
            piston_direction,
        ) {
            if extending && blocks::piston_behavior(next_state) == PistonBehavior::Popped {
                plan.to_destroy.push(start_pos);
                return Some(plan);
            }
            return None;
        }

        if !Self::add_block_line(world, piston_pos, &mut plan, start_pos, push_direction) {
            return None;
        }

        let mut i = 0;
        while i < plan.to_push.len() {
            let pos = plan.to_push[i];
            let st = world.get_block(pos).unwrap_or(VanillaBlockState::AIR);
            if Self::is_sticky(st) && !Self::add_branching_blocks(world, piston_pos, &mut plan, pos)
            {
                return None;
            }
            i += 1;
        }

        Some(plan)
    }

    fn add_block_line(
        world: &dyn WorldAccess,
        piston_pos: BlockPos,
        plan: &mut PistonPlan,
        start: BlockPos,
        direction: Direction,
    ) -> bool {
        let mut next_state = world.get_block(start).unwrap_or(VanillaBlockState::AIR);
        if is_air(next_state) {
            return true;
        }
        if !Self::is_pushable(
            world,
            next_state,
            start,
            plan.push_direction,
            false,
            direction,
        ) {
            return true;
        }
        if start == piston_pos || plan.to_push.contains(&start) {
            return true;
        }

        let mut block_count: usize = 1;
        if block_count + plan.to_push.len() > PISTON_PUSH_LIMIT {
            return false;
        }

        while Self::is_sticky(next_state) {
            let pos = plan
                .push_direction
                .opposite()
                .offset_by(start, block_count as i32);
            let prev_state = next_state;
            next_state = world.get_block(pos).unwrap_or(VanillaBlockState::AIR);
            if is_air(next_state)
                || !Self::can_stick_to_each_other(prev_state, next_state)
                || !Self::is_pushable(
                    world,
                    next_state,
                    pos,
                    plan.push_direction,
                    false,
                    plan.push_direction.opposite(),
                )
                || pos == piston_pos
            {
                break;
            }
            block_count += 1;
            if block_count + plan.to_push.len() > PISTON_PUSH_LIMIT {
                return false;
            }
        }

        let mut blocks_added: usize = 0;
        for rev in (0..block_count).rev() {
            plan.to_push
                .push(plan.push_direction.opposite().offset_by(start, rev as i32));
            blocks_added += 1;
        }

        let mut step: i32 = 1;
        loop {
            let pos = plan.push_direction.offset_by(start, step);
            if let Some(collision_pos) = plan.to_push.iter().position(|&p| p == pos) {
                Self::reorder_list_at_collision(&mut plan.to_push, blocks_added, collision_pos);
                let check_end =
                    (collision_pos + blocks_added).min(plan.to_push.len().saturating_sub(1));
                let mut j = 0;
                while j <= check_end {
                    let bpos = plan.to_push[j];
                    let bst = world.get_block(bpos).unwrap_or(VanillaBlockState::AIR);
                    if Self::is_sticky(bst)
                        && !Self::add_branching_blocks(world, piston_pos, plan, bpos)
                    {
                        return false;
                    }
                    j += 1;
                }
                return true;
            }

            let Ok(st) = world.get_block(pos) else {
                return false;
            };
            if is_air(st) {
                return true;
            }
            if !Self::is_pushable(
                world,
                st,
                pos,
                plan.push_direction,
                true,
                plan.push_direction,
            ) || pos == piston_pos
            {
                return false;
            }
            if blocks::piston_behavior(st) == PistonBehavior::Popped {
                plan.to_destroy.push(pos);
                return true;
            }
            if plan.to_push.len() >= PISTON_PUSH_LIMIT {
                return false;
            }
            plan.to_push.push(pos);
            blocks_added += 1;
            step += 1;
        }
    }

    fn reorder_list_at_collision(
        to_push: &mut Vec<BlockPos>,
        blocks_added: usize,
        collision_pos: usize,
    ) {
        let len = to_push.len();
        let split = len.saturating_sub(blocks_added);
        let head = to_push[..collision_pos].to_vec();
        let last_line = to_push[split..].to_vec();
        let middle = to_push[collision_pos..split].to_vec();
        to_push.clear();
        to_push.extend(head);
        to_push.extend(last_line);
        to_push.extend(middle);
    }

    fn add_branching_blocks(
        world: &dyn WorldAccess,
        piston_pos: BlockPos,
        plan: &mut PistonPlan,
        from_pos: BlockPos,
    ) -> bool {
        let from_state = world.get_block(from_pos).unwrap_or(VanillaBlockState::AIR);
        for dir in Direction::ALL {
            if !dir.same_axis(plan.push_direction) {
                let neighbour_pos = dir.offset(from_pos);
                let neighbour_state = world
                    .get_block(neighbour_pos)
                    .unwrap_or(VanillaBlockState::AIR);
                if Self::can_stick_to_each_other(neighbour_state, from_state)
                    && !Self::add_block_line(world, piston_pos, plan, neighbour_pos, dir)
                {
                    return false;
                }
            }
        }
        true
    }
}

trait CryingObsidianExt {
    fn crying_obsidian_fallback(&self) -> BlockId;
}

impl CryingObsidianExt for RedstoneBlockIds {
    fn crying_obsidian_fallback(&self) -> BlockId {
        // Crying obsidian has Immoveable in MC 26.3, already rejected by PistonBehavior::Immoveable.
        self.obsidian
    }
}

mod automation;
pub mod sculk;

/// Bounded MC 26.3 redstone simulation engine.
pub struct RedstoneEngine {
    sculk: sculk::Listeners,
    disabled: HashMap<BlockPos, u16>,
    crafting_until: HashMap<BlockPos, u64>,
    tool_damage: HashMap<(BlockPos, usize), u16>,
    pickups: Vec<(i32, u8)>,
    protected: HashSet<(BlockPos, usize)>,
    automation: automation::Components,
    moved_stacks: HashMap<(BlockPos, usize), StackOrigin>,
    experimental_wire: bool,
    defer_events: bool,
    current_tick: u64,
    next_seq: u64,
    next_entity_id: u64,
    rng_state: u64,
    tick_heap: BinaryHeap<ScheduledTick>,
    scheduled_keys: HashSet<(BlockPos, BlockId)>,
    pending_block_events: VecDeque<PendingBlockEvent>,
    torch_toggles: VecDeque<TorchToggle>,
    comparator_outputs: HashMap<BlockPos, u8>,
    containers: HashMap<BlockPos, ContainerState>,
    lecterns: HashMap<BlockPos, LecternData>,
    hopper_cooldowns: HashMap<BlockPos, u8>,
    item_frames: HashMap<(BlockPos, Direction), ItemFrameInfo>,
    chiseled_bookshelf_last_slot: HashMap<BlockPos, u8>,
    jukebox_signals: HashMap<BlockPos, u8>,
    trapped_chest_viewers: HashMap<BlockPos, u8>,
    daylight_detectors: HashSet<BlockPos>,
    ground_items: Vec<GroundItem>,
    primed_tnt: Vec<PrimedTntState>,
    dispensed_projectiles: Vec<DispensedProjectile>,
    moving_pistons: BTreeMap<BlockPos, MovingPistonState>,
    events: Vec<RedstoneEvent>,
    dispenser_actions: Vec<DispenserAction>,
}

impl Default for RedstoneEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RedstoneEngine {
    pub fn new() -> Self {
        Self::with_seed(0x5EED_2630_1337_C0DE)
    }

    pub fn with_seed(seed: u64) -> Self {
        Self {
            sculk: Default::default(),
            disabled: Default::default(),
            crafting_until: Default::default(),
            tool_damage: Default::default(),
            pickups: Vec::new(),
            automation: automation::Components::default(),
            moved_stacks: HashMap::new(),
            protected: HashSet::new(),
            experimental_wire: false,
            defer_events: false,
            current_tick: 0,
            next_seq: 0,
            next_entity_id: 1,
            rng_state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
            tick_heap: BinaryHeap::new(),
            scheduled_keys: HashSet::new(),
            pending_block_events: VecDeque::new(),
            torch_toggles: VecDeque::new(),
            comparator_outputs: HashMap::new(),
            containers: HashMap::new(),
            lecterns: HashMap::new(),
            hopper_cooldowns: HashMap::new(),
            item_frames: HashMap::new(),
            chiseled_bookshelf_last_slot: HashMap::new(),
            jukebox_signals: HashMap::new(),
            trapped_chest_viewers: HashMap::new(),
            daylight_detectors: HashSet::new(),
            ground_items: Vec::new(),
            primed_tnt: Vec::new(),
            dispensed_projectiles: Vec::new(),
            moving_pistons: BTreeMap::new(),
            events: Vec::new(),
            dispenser_actions: Vec::new(),
        }
    }

    #[inline]
    pub fn current_tick(&self) -> u64 {
        self.current_tick
    }

    #[inline]
    pub fn pending_ticks_len(&self) -> usize {
        self.tick_heap.len()
    }

    #[inline]
    pub fn primed_tnt(&self) -> &[PrimedTntState] {
        &self.primed_tnt
    }

    #[inline]
    pub fn dispensed_projectiles(&self) -> &[DispensedProjectile] {
        &self.dispensed_projectiles
    }

    pub fn take_dispensed_projectiles(&mut self) -> Vec<DispensedProjectile> {
        std::mem::take(&mut self.dispensed_projectiles)
    }

    #[inline]
    pub fn moving_pistons(&self) -> &BTreeMap<BlockPos, MovingPistonState> {
        &self.moving_pistons
    }

    #[inline]
    pub fn events(&self) -> &[RedstoneEvent] {
        &self.events
    }

    pub fn take_events(&mut self) -> Vec<RedstoneEvent> {
        std::mem::take(&mut self.events)
    }

    #[inline]
    pub fn dispenser_actions(&self) -> &[DispenserAction] {
        &self.dispenser_actions
    }

    pub fn take_dispenser_actions(&mut self) -> Vec<DispenserAction> {
        std::mem::take(&mut self.dispenser_actions)
    }

    pub fn set_experimental_wire(&mut self, enabled: bool) {
        self.experimental_wire = enabled;
    }
    pub fn set_defer_block_events(&mut self, enabled: bool) {
        self.defer_events = enabled;
    }
    fn queue_piston_event(&mut self, ev: PendingBlockEvent) {
        if self.pending_block_events.len() < MAX_NEIGHBOR_UPDATES
            && !self.pending_block_events.contains(&ev)
        {
            self.pending_block_events.push_back(ev);
        }
    }

    pub fn set_container(&mut self, pos: BlockPos, container: ContainerState) {
        self.containers.insert(pos, container);
    }

    pub fn get_container(&self, pos: BlockPos) -> Option<&ContainerState> {
        self.containers.get(&pos)
    }

    pub fn get_container_mut(&mut self, pos: BlockPos) -> Option<&mut ContainerState> {
        self.containers.get_mut(&pos)
    }

    pub fn remove_container(&mut self, pos: BlockPos) -> Option<ContainerState> {
        self.automation.inputs.retain(|&(p, _), _| p != pos);
        self.disabled.remove(&pos);
        self.crafting_until.remove(&pos);
        self.tool_damage.retain(|&(p, _), _| p != pos);
        self.protected.retain(|&(p, _)| p != pos);
        self.moved_stacks.retain(|&(p, _), _| p != pos);
        self.hopper_cooldowns.remove(&pos);
        self.containers.remove(&pos)
    }

    pub fn set_comparator_signal(&mut self, pos: BlockPos, signal: u8) {
        self.comparator_outputs.insert(pos, signal.min(15));
    }

    pub fn get_comparator_signal(&self, pos: BlockPos) -> u8 {
        self.comparator_outputs.get(&pos).copied().unwrap_or(0)
    }

    pub fn set_lectern(&mut self, pos: BlockPos, lectern: LecternData) {
        self.lecterns.insert(pos, lectern);
    }

    pub fn set_item_frame(&mut self, frame: ItemFrameInfo) {
        self.item_frames.insert((frame.pos, frame.facing), frame);
    }

    pub fn remove_item_frame(&mut self, pos: BlockPos, facing: Direction) {
        self.item_frames.remove(&(pos, facing));
    }

    pub fn set_chiseled_bookshelf_last_slot(&mut self, pos: BlockPos, slot: u8) {
        self.chiseled_bookshelf_last_slot
            .insert(pos, slot.clamp(1, 6));
    }

    pub fn set_jukebox_record_signal(&mut self, pos: BlockPos, signal: u8) {
        self.jukebox_signals.insert(pos, signal.min(15));
    }

    pub fn set_trapped_chest_viewers(&mut self, pos: BlockPos, viewers: u8) {
        self.trapped_chest_viewers.insert(pos, viewers);
    }

    pub fn add_ground_item(&mut self, pos: BlockPos, item: VanillaItemId, count: u8) {
        if count > 0 {
            self.ground_items.push(GroundItem {
                components: false,
                id: None,
                pos,
                item,
                count,
            });
        }
    }

    pub fn set_hopper_cooldown(&mut self, pos: BlockPos, cooldown: u8) {
        self.hopper_cooldowns.insert(pos, cooldown);
    }

    pub fn hopper_cooldown(&self, pos: BlockPos) -> u8 {
        self.hopper_cooldowns.get(&pos).copied().unwrap_or(0)
    }

    fn next_rand_u64(&mut self) -> u64 {
        let mut x = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.rng_state = x;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    fn next_rand_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_rand_u64() % (bound as u64)) as usize
    }

    fn schedule_tick(
        &mut self,
        pos: BlockPos,
        block: BlockId,
        delay: u32,
        priority: RedstoneTickPriority,
    ) {
        let key = (pos, block);
        if self.scheduled_keys.len() >= MAX_PENDING_REDSTONE_TICKS
            || self.scheduled_keys.contains(&key)
        {
            return;
        }
        let target_tick = self.current_tick.saturating_add(u64::from(delay.max(1)));
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.scheduled_keys.insert(key);
        self.tick_heap.push(ScheduledTick {
            target_tick,
            priority,
            seq,
            pos,
            block,
        });
    }

    #[inline]
    fn has_scheduled_tick(&self, pos: BlockPos, block: BlockId) -> bool {
        self.scheduled_keys.contains(&(pos, block))
    }

    // -----------------------------------------------------------------------
    // Power & Signal Calculations
    // -----------------------------------------------------------------------

    /// Returns direct (strong) power emitted by the block at `pos` into the block
    /// located at `pos.relative(dir.opposite())` (`dir` points from receiver to `pos`).
    pub fn get_direct_signal(&self, world: &dyn WorldAccess, pos: BlockPos, dir: Direction) -> u8 {
        self.get_direct_signal_inner(world, pos, dir, false)
    }

    fn get_direct_signal_inner(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        dir: Direction,
        suppress_wire: bool,
    ) -> u8 {
        let Ok(state) = world.get_block(pos) else {
            return 0;
        };
        let Some(bid) = state_to_block(state) else {
            return 0;
        };
        let ids = block_ids();
        if bid == ids.sculk_sensor || bid == ids.calibrated_sculk_sensor {
            return if dir == Direction::Up {
                get_u8_prop(state, "power")
            } else {
                0
            };
        }

        if bid == ids.redstone_wire {
            return if suppress_wire {
                0
            } else {
                self.get_signal_inner(world, pos, dir, false)
            };
        }
        if bid == ids.redstone_torch || bid == ids.redstone_wall_torch {
            return if dir == Direction::Down && get_bool_prop(state, "lit") {
                15
            } else {
                0
            };
        }
        if bid == ids.repeater {
            if state_facing(state) == Some(dir) && get_bool_prop(state, "powered") {
                return 15;
            }
            return 0;
        }
        if bid == ids.comparator {
            if state_facing(state) == Some(dir) && get_bool_prop(state, "powered") {
                return self.get_comparator_signal(pos);
            }
            return 0;
        }
        if bid == ids.observer {
            return if state_facing(state) == Some(dir) && get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        if bid == ids.lever || is_button_id(bid) {
            return if get_bool_prop(state, "powered")
                && face_attached_connected_dir(state) == Some(dir)
            {
                15
            } else {
                0
            };
        }
        if is_pressure_plate_id(bid) {
            return if dir == Direction::Up {
                self.pressure_plate_signal(state, bid)
            } else {
                0
            };
        }
        if bid == ids.detector_rail {
            return if dir == Direction::Up && get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        if bid == ids.tripwire_hook {
            return if get_bool_prop(state, "powered") && state_facing(state) == Some(dir) {
                15
            } else {
                0
            };
        }
        if bid == ids.lectern {
            return if dir == Direction::Up && get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        if bid == ids.trapped_chest {
            return if dir == Direction::Up {
                self.trapped_chest_viewers
                    .get(&pos)
                    .copied()
                    .unwrap_or(0)
                    .min(15)
            } else {
                0
            };
        }
        if bid == ids.lightning_rod {
            return if get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        0
    }

    /// Returns the maximum direct signal entering a block at `pos` from any of its 6 faces.
    pub fn get_direct_signal_to(&self, world: &dyn WorldAccess, pos: BlockPos) -> u8 {
        self.get_direct_signal_to_inner(world, pos, false)
    }

    fn get_direct_signal_to_inner(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        suppress_wire: bool,
    ) -> u8 {
        let mut best = 0_u8;
        for dir in Direction::ALL {
            let sig = self.get_direct_signal_inner(world, dir.offset(pos), dir, suppress_wire);
            if sig >= 15 {
                return 15;
            }
            if sig > best {
                best = sig;
            }
        }
        best
    }

    /// Returns weak + conductor-relayed power emitted by `pos` toward `pos.relative(dir.opposite())`.
    pub fn get_signal(&self, world: &dyn WorldAccess, pos: BlockPos, dir: Direction) -> u8 {
        self.get_signal_inner(world, pos, dir, false)
    }

    fn get_signal_inner(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        dir: Direction,
        suppress_wire: bool,
    ) -> u8 {
        let Ok(state) = world.get_block(pos) else {
            return 0;
        };
        let own = self.get_own_signal_for_dir(world, pos, state, dir, suppress_wire);
        if is_redstone_conductor(state) {
            own.max(self.get_direct_signal_to_inner(world, pos, suppress_wire))
        } else {
            own
        }
    }

    fn get_own_signal_for_dir(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        dir: Direction,
        suppress_wire: bool,
    ) -> u8 {
        let Some(bid) = state_to_block(state) else {
            return 0;
        };
        let ids = block_ids();
        if bid == ids.sculk_sensor || bid == ids.calibrated_sculk_sensor {
            return if bid == ids.calibrated_sculk_sensor
                && state_facing(state) == Some(dir.opposite())
            {
                0
            } else {
                get_u8_prop(state, "power")
            };
        }

        if bid == ids.redstone_wire {
            if suppress_wire || dir == Direction::Down {
                return 0;
            }
            let power = get_u8_prop(state, "power");
            if power == 0 {
                return 0;
            }
            if dir == Direction::Up {
                return power;
            }
            let conn_state = self.compute_wire_connection_state(world, pos, state);
            let side_prop = dir.opposite().as_str();
            return match get_property(conn_state, side_prop) {
                Some("side" | "up") => power,
                _ => 0,
            };
        }
        if bid == ids.redstone_torch {
            return if dir != Direction::Up && get_bool_prop(state, "lit") {
                15
            } else {
                0
            };
        }
        if bid == ids.redstone_wall_torch {
            return if state_facing(state) != Some(dir) && get_bool_prop(state, "lit") {
                15
            } else {
                0
            };
        }
        if bid == ids.repeater {
            return if state_facing(state) == Some(dir) && get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        if bid == ids.comparator {
            return if state_facing(state) == Some(dir) && get_bool_prop(state, "powered") {
                self.get_comparator_signal(pos)
            } else {
                0
            };
        }
        if bid == ids.observer {
            return if state_facing(state) == Some(dir) && get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        if bid == ids.redstone_block {
            return 15;
        }
        if bid == ids.target || bid == ids.daylight_detector {
            return get_u8_prop(state, "power");
        }
        if bid == ids.lever || is_button_id(bid) {
            return if get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        if is_pressure_plate_id(bid) {
            return self.pressure_plate_signal(state, bid);
        }
        if bid == ids.detector_rail
            || bid == ids.tripwire_hook
            || bid == ids.lectern
            || bid == ids.lightning_rod
        {
            return if get_bool_prop(state, "powered") {
                15
            } else {
                0
            };
        }
        if bid == ids.trapped_chest {
            return self
                .trapped_chest_viewers
                .get(&pos)
                .copied()
                .unwrap_or(0)
                .min(15);
        }
        0
    }

    #[inline]
    fn pressure_plate_signal(&self, state: VanillaBlockState, bid: BlockId) -> u8 {
        let ids = block_ids();
        if bid == ids.light_weighted_pressure_plate || bid == ids.heavy_weighted_pressure_plate {
            get_u8_prop(state, "power")
        } else if get_bool_prop(state, "powered") {
            15
        } else {
            0
        }
    }

    /// Returns the best neighbor signal received at `pos` (`0..=15`).
    pub fn get_best_neighbor_signal(&self, world: &dyn WorldAccess, pos: BlockPos) -> u8 {
        self.get_best_neighbor_signal_inner(world, pos, false)
    }

    fn get_best_neighbor_signal_inner(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        suppress_wire: bool,
    ) -> u8 {
        let mut best = 0_u8;
        for dir in Direction::ALL {
            let sig = self.get_signal_inner(world, dir.offset(pos), dir, suppress_wire);
            if sig >= 15 {
                return 15;
            }
            if sig > best {
                best = sig;
            }
        }
        best
    }

    #[inline]
    pub fn has_neighbor_signal(&self, world: &dyn WorldAccess, pos: BlockPos) -> bool {
        self.get_best_neighbor_signal(world, pos) > 0
    }

    #[inline]
    pub fn has_signal(&self, world: &dyn WorldAccess, pos: BlockPos, dir: Direction) -> bool {
        self.get_signal(world, pos, dir) > 0
    }

    /// Piston/Dispenser/Dropper quasi-connectivity check (direct neighbor signal OR `pos.above()`).
    pub fn has_quasi_connectivity_signal(&self, world: &dyn WorldAccess, pos: BlockPos) -> bool {
        self.has_neighbor_signal(world, pos)
            || self.has_neighbor_signal(world, Direction::Up.offset(pos))
    }

    /// Piston-specific neighbor signal check (`PistonBaseBlock.getNeighborSignal`).
    fn piston_has_neighbor_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        push_direction: Direction,
    ) -> bool {
        for dir in Direction::ALL {
            if dir != push_direction && self.has_signal(world, dir.offset(pos), dir) {
                return true;
            }
        }
        if self.has_signal(world, pos, Direction::Down) {
            return true;
        }
        let above = Direction::Up.offset(pos);
        for dir in Direction::ALL {
            if dir != Direction::Down && self.has_signal(world, dir.offset(above), dir) {
                return true;
            }
        }
        false
    }

    /// Control input signal for repeater locking (`only_diodes = true`) or comparator side subtraction.
    fn get_control_input_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        dir: Direction,
        only_diodes: bool,
    ) -> u8 {
        let Ok(state) = world.get_block(pos) else {
            return 0;
        };
        let Some(bid) = state_to_block(state) else {
            return 0;
        };
        let ids = block_ids();
        if only_diodes {
            if is_diode_id(bid) {
                self.get_direct_signal(world, pos, dir)
            } else {
                0
            }
        } else if bid == ids.redstone_block {
            15
        } else if bid == ids.redstone_wire {
            get_u8_prop(state, "power")
        } else if is_signal_source(state) {
            self.get_direct_signal(world, pos, dir)
        } else {
            0
        }
    }

    // -----------------------------------------------------------------------
    // Redstone Wire Connection Shape & Power Propagation
    // -----------------------------------------------------------------------

    fn wire_can_survive_on(&self, state: VanillaBlockState) -> bool {
        let Some(bid) = state_to_block(state) else {
            return false;
        };
        is_face_sturdy(state, Direction::Up) || bid == block_ids().hopper
    }

    fn wire_should_connect_to(state: VanillaBlockState, dir: Option<Direction>) -> bool {
        let Some(bid) = state_to_block(state) else {
            return false;
        };
        let ids = block_ids();
        if bid == ids.redstone_wire {
            return true;
        }
        if is_diode_id(bid) {
            let Some(facing) = state_facing(state) else {
                return false;
            };
            return dir.is_some_and(|d| d == facing || d == facing.opposite());
        }
        if bid == ids.observer {
            return dir.is_some_and(|d| state_facing(state) == Some(d));
        }
        is_signal_source(state)
    }

    fn wire_is_dot(state: VanillaBlockState) -> bool {
        get_property(state, "north") == Some("none")
            && get_property(state, "south") == Some("none")
            && get_property(state, "east") == Some("none")
            && get_property(state, "west") == Some("none")
    }

    fn wire_get_connecting_side(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        dir: Direction,
        can_connect_up: bool,
    ) -> &'static str {
        let rel_pos = dir.offset(pos);
        let rel_state = world.get_block(rel_pos).unwrap_or(VanillaBlockState::AIR);
        let rel_bid = state_to_block(rel_state);

        if can_connect_up {
            let placeable_above =
                rel_bid.is_some_and(is_trapdoor_id) || self.wire_can_survive_on(rel_state);
            let up_state = world
                .get_block(Direction::Up.offset(rel_pos))
                .unwrap_or(VanillaBlockState::AIR);
            if placeable_above && Self::wire_should_connect_to(up_state, None) {
                if is_face_sturdy(rel_state, dir.opposite()) {
                    return "up";
                }
                return "side";
            }
        }

        if Self::wire_should_connect_to(rel_state, Some(dir)) {
            return "side";
        }
        if !is_redstone_conductor(rel_state) {
            let down_state = world
                .get_block(Direction::Down.offset(rel_pos))
                .unwrap_or(VanillaBlockState::AIR);
            if Self::wire_should_connect_to(down_state, None) {
                return "side";
            }
        }
        "none"
    }

    /// Computes exact directional connection shape (`none`/`side`/`up` for N/E/S/W) for `redstone_wire`.
    pub fn compute_wire_connection_state(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> VanillaBlockState {
        let was_dot = Self::wire_is_dot(state);
        let above_state = world
            .get_block(Direction::Up.offset(pos))
            .unwrap_or(VanillaBlockState::AIR);
        let can_connect_up = !is_redstone_conductor(above_state);

        let mut updated = default_state(block_ids().redstone_wire).unwrap_or(state);
        let power = get_u8_prop(state, "power");
        updated = set_u8_prop(updated, "power", power);

        for dir in Direction::HORIZONTAL {
            let side = self.wire_get_connecting_side(world, pos, dir, can_connect_up);
            updated = with_property(updated, dir.as_str(), side).unwrap_or(updated);
        }

        if was_dot && Self::wire_is_dot(updated) {
            return updated;
        }

        let north = get_property(updated, "north") != Some("none");
        let south = get_property(updated, "south") != Some("none");
        let east = get_property(updated, "east") != Some("none");
        let west = get_property(updated, "west") != Some("none");
        let ns_empty = !north && !south;
        let ew_empty = !east && !west;

        if !west && ns_empty {
            updated = with_property(updated, "west", "side").unwrap_or(updated);
        }
        if !east && ns_empty {
            updated = with_property(updated, "east", "side").unwrap_or(updated);
        }
        if !north && ew_empty {
            updated = with_property(updated, "north", "side").unwrap_or(updated);
        }
        if !south && ew_empty {
            updated = with_property(updated, "south", "side").unwrap_or(updated);
        }
        updated
    }

    /// Stage both waves before notifying neighbors. Wires losing their old
    /// source discharge in discovery order. Each external source then starts
    /// a FIFO wave, revisiting a wire only when a stronger path reaches it.
    fn evaluate_wire_waves(
        &self,
        world: &dyn WorldAccess,
        network: &HashSet<BlockPos>,
        wires: &mut [(BlockPos, VanillaBlockState)],
    ) -> HashMap<BlockPos, u8> {
        let mut pending = VecDeque::new();
        let mut levels = HashMap::with_capacity(wires.len());
        for &(p, _) in wires.iter() {
            let direct = self.get_best_neighbor_signal_inner(world, p, true).min(15);
            levels.insert(p, direct);
            if direct > 0 {
                pending.push_back(p);
            }
        }
        let mut order = HashMap::with_capacity(wires.len());
        // A wire can gain at most fifteen levels, bounding work at 15 * network.len().
        while let Some(p) = pending.pop_front() {
            let rank = order.len();
            order.entry(p).or_insert(rank);
            let next = levels.get(&p).copied().unwrap_or(0).saturating_sub(1);
            if next == 0 {
                continue;
            }
            let conductor = |q| world.get_block(q).is_ok_and(is_redstone_conductor);
            let up = !conductor(Direction::Up.offset(p));
            let down = conductor(Direction::Down.offset(p));
            for dir in Direction::HORIZONTAL {
                let side = dir.offset(p);
                for (q, connected) in [
                    (side, true),
                    (Direction::Up.offset(side), up),
                    (Direction::Down.offset(side), down && !conductor(side)),
                ] {
                    if connected
                        && network.contains(&q)
                        && let Some(level) = levels.get_mut(&q)
                        && next > *level
                    {
                        *level = next;
                        pending.push_back(q);
                    }
                }
            }
        }
        wires.sort_by_key(|&(p, state)| {
            let level = levels.get(&p).copied().unwrap_or(0);
            if get_u8_prop(state, "power") > level {
                (false, 0)
            } else {
                (true, order.get(&p).copied().unwrap_or(usize::MAX))
            }
        });
        levels
    }

    fn update_wire_power_strength(
        &self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        _state: VanillaBlockState,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        const MAX_WIRE_NETWORK: usize = 4096;
        let wire_id = block_ids().redstone_wire;

        let mut wire_set: HashSet<BlockPos> = HashSet::new();
        let mut bfs: VecDeque<BlockPos> = VecDeque::new();
        let mut wires: Vec<(BlockPos, VanillaBlockState)> = Vec::new();

        if let Ok(st) = world.get_block(pos)
            && state_to_block(st) == Some(wire_id)
            && wire_set.insert(pos)
        {
            bfs.push_back(pos);
            wires.push((pos, st));
        }

        while let Some(u) = bfs.pop_front() {
            if wires.len() >= MAX_WIRE_NETWORK {
                break;
            }
            for dir in Direction::HORIZONTAL {
                let side = dir.offset(u);
                for cand in [
                    side,
                    Direction::Up.offset(side),
                    Direction::Down.offset(side),
                ] {
                    if wires.len() >= MAX_WIRE_NETWORK {
                        break;
                    }
                    if !wire_set.contains(&cand)
                        && let Ok(cst) = world.get_block(cand)
                        && state_to_block(cst) == Some(wire_id)
                        && wire_set.insert(cand)
                    {
                        bfs.push_back(cand);
                        wires.push((cand, cst));
                    }
                }
            }
        }

        if wires.is_empty() {
            return Ok(());
        }

        let powers = if self.experimental_wire {
            self.evaluate_wire_waves(world, &wire_set, &mut wires)
        } else {
            let mut powers: HashMap<BlockPos, u8> = HashMap::with_capacity(wires.len());
            let mut buckets: [Vec<BlockPos>; 16] = Default::default();
            for &(w, _) in &wires {
                let sig = self.get_best_neighbor_signal_inner(world, w, true).min(15);
                powers.insert(w, sig);
                if sig > 0 {
                    buckets[usize::from(sig)].push(w);
                }
            }

            for lvl in (2_u8..=15_u8).rev() {
                let mut idx = 0;
                while idx < buckets[usize::from(lvl)].len() {
                    let u = buckets[usize::from(lvl)][idx];
                    idx += 1;
                    if powers.get(&u).copied().unwrap_or(0) > lvl {
                        continue;
                    }
                    let next_lvl = lvl - 1;
                    let above_u_conductor = is_redstone_conductor(
                        world
                            .get_block(Direction::Up.offset(u))
                            .unwrap_or(VanillaBlockState::AIR),
                    );

                    for dir in Direction::HORIZONTAL {
                        let side = dir.offset(u);
                        let side_state = world.get_block(side).unwrap_or(VanillaBlockState::AIR);
                        let side_conductor = is_redstone_conductor(side_state);

                        if wire_set.contains(&side)
                            && powers.get(&side).copied().unwrap_or(0) < next_lvl
                        {
                            powers.insert(side, next_lvl);
                            buckets[usize::from(next_lvl)].push(side);
                        }

                        if !above_u_conductor {
                            let up_pos = Direction::Up.offset(side);
                            if wire_set.contains(&up_pos)
                                && powers.get(&up_pos).copied().unwrap_or(0) < next_lvl
                            {
                                powers.insert(up_pos, next_lvl);
                                buckets[usize::from(next_lvl)].push(up_pos);
                            }
                        }

                        if !side_conductor {
                            let down_pos = Direction::Down.offset(side);
                            if wire_set.contains(&down_pos)
                                && powers.get(&down_pos).copied().unwrap_or(0) < next_lvl
                            {
                                let down_u = world
                                    .get_block(Direction::Down.offset(u))
                                    .unwrap_or(VanillaBlockState::AIR);
                                if is_redstone_conductor(down_u) {
                                    powers.insert(down_pos, next_lvl);
                                    buckets[usize::from(next_lvl)].push(down_pos);
                                }
                            }
                        }
                    }
                }
            }

            powers
        };
        for (w, old_state) in wires {
            let target_strength = powers.get(&w).copied().unwrap_or(0);
            let shaped = self.compute_wire_connection_state(world, w, old_state);
            let new_state = set_u8_prop(shaped, "power", target_strength);
            let power_changed = get_u8_prop(old_state, "power") != target_strength;

            if new_state != old_state && world.get_block(w)? == old_state {
                world.set_block(w, new_state)?;
            }

            if power_changed && self.experimental_wire {
                Self::notify_wire_outputs(world, queue, w, shaped, &wire_set);
            } else if power_changed {
                Self::enqueue_neighbors_skip_set(queue, w, &wire_set);
                for dir in Direction::ALL {
                    Self::enqueue_neighbors_skip_set(queue, dir.offset(w), &wire_set);
                }
            }
        }
        Ok(())
    }

    // Experimental wires notify their outputs in wave order. Only a
    // conductor can relay the update to a second ring of neighbors.
    fn notify_wire_outputs(
        world: &dyn WorldAccess,
        queue: &mut NeighborQueue,
        pos: BlockPos,
        state: VanillaBlockState,
        network: &HashSet<BlockPos>,
    ) {
        for dir in Direction::HORIZONTAL.into_iter().chain([Direction::Down]) {
            if dir != Direction::Down && get_property(state, dir.as_str()) == Some("none") {
                continue;
            }
            let target = dir.offset(pos);
            if network.contains(&target) {
                continue;
            }
            queue.push_back((target, Some(dir.opposite())));
            if world.get_block(target).is_ok_and(is_redstone_conductor) {
                for out in Direction::HORIZONTAL
                    .into_iter()
                    .chain([Direction::Down, Direction::Up])
                {
                    let next = out.offset(target);
                    if !network.contains(&next) {
                        queue.push_back((next, Some(out.opposite())));
                    }
                }
            }
        }
    }

    fn enqueue_neighbors_of_neighboring_wires(
        world: &dyn WorldAccess,
        pos: BlockPos,
        queue: &mut NeighborQueue,
    ) {
        let wire_id = block_ids().redstone_wire;
        let mut check_corner = |p: BlockPos| {
            if world
                .get_block(p)
                .ok()
                .is_some_and(|st| state_to_block(st) == Some(wire_id))
            {
                Self::enqueue_neighbors(queue, p, None);
                for dir in Direction::ALL {
                    Self::enqueue_neighbors(queue, dir.offset(p), None);
                }
            }
        };

        for dir in Direction::HORIZONTAL {
            check_corner(dir.offset(pos));
        }
        for dir in Direction::HORIZONTAL {
            let target = dir.offset(pos);
            let st = world.get_block(target).unwrap_or(VanillaBlockState::AIR);
            if is_redstone_conductor(st) {
                check_corner(Direction::Up.offset(target));
            } else {
                check_corner(Direction::Down.offset(target));
            }
        }
    }

    // -----------------------------------------------------------------------
    // Analog Output (Comparator)
    // -----------------------------------------------------------------------

    /// Returns vanilla comparator analog output signal (`0..=15`) at `pos`.
    pub fn get_analog_output_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        _dir: Direction,
    ) -> u8 {
        let Ok(state) = world.get_block(pos) else {
            return 0;
        };
        let Some(bid) = state_to_block(state) else {
            return 0;
        };
        let ids = block_ids();
        if bid == ids.sculk_sensor || bid == ids.calibrated_sculk_sensor {
            return if get_property(state, "sculk_sensor_phase") == Some("active") {
                self.get_comparator_signal(pos)
            } else {
                0
            };
        }

        if bid == ids.composter {
            return get_u8_prop(state, "level").min(8);
        }
        if bid == ids.lava_cauldron {
            return 3;
        }
        if bid == ids.water_cauldron || bid == ids.powder_snow_cauldron {
            return get_u8_prop(state, "level").min(3);
        }
        if bid == ids.cauldron {
            return 0;
        }
        if bid == ids.lectern {
            if !get_bool_prop(state, "has_book") {
                return 0;
            }
            if let Some(lectern) = self.lecterns.get(&pos) {
                return lectern.comparator_signal();
            }
            return 1;
        }
        if bid == ids.chiseled_bookshelf {
            if let Some(&slot) = self.chiseled_bookshelf_last_slot.get(&pos) {
                return slot;
            }
            let mut occupied = 0_u8;
            for i in 0..6 {
                let prop = match i {
                    0 => "slot_0_occupied",
                    1 => "slot_1_occupied",
                    2 => "slot_2_occupied",
                    3 => "slot_3_occupied",
                    4 => "slot_4_occupied",
                    _ => "slot_5_occupied",
                };
                if get_bool_prop(state, prop) {
                    occupied = i + 1;
                }
            }
            return occupied;
        }
        if bid == ids.end_portal_frame {
            return if get_bool_prop(state, "eye") { 15 } else { 0 };
        }
        if bid == ids.cake {
            let bites = get_u8_prop(state, "bites").min(6);
            return (7 - bites) * 2;
        }
        if bid == ids.beehive || bid == ids.bee_nest {
            return get_u8_prop(state, "honey_level").min(5);
        }
        if bid == ids.respawn_anchor {
            let charges = get_u8_prop(state, "charges").min(4);
            return if charges == 0 { 0 } else { charges * 4 - 1 };
        }
        if bid == ids.jukebox {
            if !get_bool_prop(state, "has_record") {
                return 0;
            }
            return self.jukebox_signals.get(&pos).copied().unwrap_or(15);
        }
        if bid == ids.crafter {
            if let Some(c) = self.containers.get(&pos) {
                let disabled = self.disabled.get(&pos).copied().unwrap_or(0);
                return c
                    .slots
                    .iter()
                    .take(9)
                    .enumerate()
                    .filter(|(i, s)| s.is_some() || disabled & (1 << i) != 0)
                    .count() as u8;
            }
            return 0;
        }
        if is_copper_bulb_id(bid) {
            return CopperBulbBlock::analog_output(state);
        }
        if is_container_block_id(bid) || bid == ids.decorated_pot {
            if let Some(container) = self.containers.get(&pos) {
                let (first, second) = automation::container_parts(world, pos);
                if let Some(other) = second
                    && let (Some(a), Some(b)) =
                        (self.containers.get(&first), self.containers.get(&other))
                {
                    let slots: Vec<_> = a.slots.iter().chain(&b.slots).take(54).copied().collect();
                    return container_comparator_signal(&slots);
                }
                return container.comparator_signal();
            }
            if let Some(be) = world.get_block_entity(pos) {
                return Self::decode_nbt_container_signal(
                    &be.nbt_payload,
                    container_slot_count(bid),
                );
            }
            return 0;
        }
        0
    }

    fn has_analog_output_signal(state: VanillaBlockState) -> bool {
        let Some(bid) = state_to_block(state) else {
            return false;
        };
        let ids = block_ids();
        bid == ids.sculk_sensor
            || bid == ids.calibrated_sculk_sensor
            || bid == ids.composter
            || bid == ids.cauldron
            || bid == ids.water_cauldron
            || bid == ids.lava_cauldron
            || bid == ids.powder_snow_cauldron
            || bid == ids.lectern
            || bid == ids.chiseled_bookshelf
            || bid == ids.end_portal_frame
            || bid == ids.cake
            || bid == ids.beehive
            || bid == ids.bee_nest
            || bid == ids.respawn_anchor
            || bid == ids.jukebox
            || bid == ids.decorated_pot
            || bid == ids.crafter
            || is_copper_bulb_id(bid)
            || is_container_block_id(bid)
    }

    fn decode_nbt_container_signal(payload: &[u8], slot_count: usize) -> u8 {
        if payload.len() < 2 || slot_count == 0 || payload[0] != 10 {
            return 0;
        }
        let try_named = payload.len() >= 3 && payload[1] == 0;
        if try_named {
            if let Some(sig) = Self::parse_nbt_container_signal(payload, slot_count, true) {
                return sig;
            }
            Self::parse_nbt_container_signal(payload, slot_count, false).unwrap_or(0)
        } else {
            if let Some(sig) = Self::parse_nbt_container_signal(payload, slot_count, false) {
                return sig;
            }
            Self::parse_nbt_container_signal(payload, slot_count, true).unwrap_or(0)
        }
    }

    fn parse_nbt_container_signal(
        payload: &[u8],
        slot_count: usize,
        named_root: bool,
    ) -> Option<u8> {
        let mut reader = NbtReader::new(payload);
        if reader.read_u8()? != 10 {
            return None;
        }
        if named_root {
            let _ = reader.read_str()?;
        }

        let mut fullness = 0.0_f32;
        let mut non_empty = 0_usize;

        loop {
            let tag = reader.read_u8()?;
            if tag == 0 {
                break;
            }
            let name = reader.read_str()?;
            if (name == "Items" || name == "items") && tag == 9 {
                let elem_tag = reader.read_u8()?;
                let list_len = usize::try_from(reader.read_i32()?).ok()?;
                if elem_tag == 0 {
                    if list_len > 0 {
                        return None;
                    }
                    continue;
                }
                if list_len > reader.remaining() {
                    return None;
                }
                if elem_tag != 10 {
                    for _ in 0..list_len {
                        skip_nbt_payload(&mut reader, elem_tag, 1)?;
                    }
                } else {
                    for _ in 0..list_len {
                        let (id_opt, count_opt) = read_nbt_item_stack(&mut reader, 1)?;
                        accumulate_nbt_item_stack(id_opt, count_opt, &mut fullness, &mut non_empty);
                    }
                }
            } else if (name == "item" || name == "Item") && tag == 10 {
                let (id_opt, count_opt) = read_nbt_item_stack(&mut reader, 1)?;
                accumulate_nbt_item_stack(id_opt, count_opt, &mut fullness, &mut non_empty);
            } else {
                skip_nbt_payload(&mut reader, tag, 1)?;
            }
        }

        if non_empty == 0 {
            return Some(0);
        }
        let avg = fullness / (slot_count as f32);
        let signal = (avg * 14.0).floor() as u8 + 1;
        Some(signal.min(15))
    }

    fn diode_input_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> u8 {
        let Some(dir) = state_facing(state) else {
            return 0;
        };
        let target_pos = dir.offset(pos);
        let input = self.get_signal(world, target_pos, dir);
        if input >= 15 {
            return 15;
        }
        let target_state = world
            .get_block(target_pos)
            .unwrap_or(VanillaBlockState::AIR);
        let wire_sig = if state_to_block(target_state) == Some(block_ids().redstone_wire) {
            get_u8_prop(target_state, "power")
        } else {
            0
        };
        input.max(wire_sig)
    }

    fn diode_alternate_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        only_diodes: bool,
    ) -> u8 {
        let Some(dir) = state_facing(state) else {
            return 0;
        };
        let cw = dir.clock_wise();
        let ccw = dir.counter_clock_wise();
        let s1 = self.get_control_input_signal(world, cw.offset(pos), cw, only_diodes);
        let s2 = self.get_control_input_signal(world, ccw.offset(pos), ccw, only_diodes);
        s1.max(s2)
    }

    fn diode_should_prioritize(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> bool {
        let Some(dir) = state_facing(state) else {
            return false;
        };
        let front_dir = dir.opposite();
        let front_state = world
            .get_block(front_dir.offset(pos))
            .unwrap_or(VanillaBlockState::AIR);
        state_to_block(front_state).is_some_and(is_diode_id)
            && state_facing(front_state) != Some(front_dir)
    }

    fn comparator_input_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> u8 {
        let mut result = self.diode_input_signal(world, pos, state);
        let Some(dir) = state_facing(state) else {
            return result;
        };
        let target_pos = dir.offset(pos);
        let target_state = world
            .get_block(target_pos)
            .unwrap_or(VanillaBlockState::AIR);
        if Self::has_analog_output_signal(target_state) {
            result = self.get_analog_output_signal(world, target_pos, dir.opposite());
        } else if result < 15 && is_redstone_conductor(target_state) {
            let behind_pos = dir.offset(target_pos);
            let behind_state = world
                .get_block(behind_pos)
                .unwrap_or(VanillaBlockState::AIR);
            let frame_sig = self
                .item_frames
                .get(&(behind_pos, dir))
                .map(|f| f.analog_output());
            let block_sig = if Self::has_analog_output_signal(behind_state) {
                Some(self.get_analog_output_signal(world, behind_pos, dir.opposite()))
            } else {
                None
            };
            if let Some(sig) = match (frame_sig, block_sig) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            } {
                result = sig;
            }
        }
        result
    }

    fn comparator_calculate_output(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> u8 {
        let input = self.comparator_input_signal(world, pos, state);
        if input == 0 {
            return 0;
        }
        let side = self.diode_alternate_signal(world, pos, state, false);
        if side > input {
            0
        } else if get_property(state, "mode") == Some("subtract") {
            input - side
        } else {
            input
        }
    }

    fn comparator_should_turn_on(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> bool {
        let input = self.comparator_input_signal(world, pos, state);
        if input == 0 {
            return false;
        }
        let side = self.diode_alternate_signal(world, pos, state, false);
        if input > side {
            true
        } else {
            input == side && get_property(state, "mode") == Some("compare")
        }
    }

    fn refresh_comparator_output(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let output = self.comparator_calculate_output(world, pos, state);
        let old = self.get_comparator_signal(pos);
        self.set_comparator_signal(pos, output);

        if old != output || get_property(state, "mode") == Some("compare") {
            let should_on = self.comparator_should_turn_on(world, pos, state);
            let is_on = get_bool_prop(state, "powered");
            if is_on && !should_on {
                world.set_block(pos, set_bool_prop(state, "powered", false))?;
            } else if !is_on && should_on {
                world.set_block(pos, set_bool_prop(state, "powered", true))?;
            }
            Self::enqueue_diode_front(queue, pos, state);
        }
        Ok(())
    }

    fn enqueue_diode_front(queue: &mut NeighborQueue, pos: BlockPos, state: VanillaBlockState) {
        if let Some(dir) = state_facing(state) {
            let front_pos = dir.opposite().offset(pos);
            queue.push_back((front_pos, Some(dir)));
            Self::enqueue_neighbors_except(queue, front_pos, dir);
        }
    }

    // -----------------------------------------------------------------------
    // Neighbor Queue & Component Update Dispatch
    // -----------------------------------------------------------------------

    fn enqueue_neighbors(
        queue: &mut NeighborQueue,
        pos: BlockPos,
        exclude_from_source: Option<Direction>,
    ) {
        for dir in Direction::UPDATE_ORDER {
            if Some(dir) != exclude_from_source {
                queue.push_back((dir.offset(pos), Some(dir.opposite())));
            }
        }
    }

    fn enqueue_neighbors_skip_set(
        queue: &mut NeighborQueue,
        pos: BlockPos,
        skip: &HashSet<BlockPos>,
    ) {
        for dir in Direction::UPDATE_ORDER {
            let target = dir.offset(pos);
            if !skip.contains(&target) {
                queue.push_back((target, Some(dir.opposite())));
            }
        }
    }

    fn enqueue_neighbors_except(queue: &mut NeighborQueue, pos: BlockPos, skip_dir: Direction) {
        Self::enqueue_neighbors(queue, pos, Some(skip_dir));
    }

    fn enqueue_torch_neighbors(queue: &mut NeighborQueue, pos: BlockPos) {
        for dir in Direction::ALL {
            Self::enqueue_neighbors(queue, dir.offset(pos), None);
        }
    }

    pub fn on_block_placed(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        old_state: VanillaBlockState,
    ) -> Result<RedstoneStepStats, WorldError> {
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        let state = world.get_block(pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(stats);
        };
        let ids = block_ids();

        if state_to_block(old_state) != Some(bid) {
            self.track_sculk(pos, state);
            if is_container_block_id(bid) && world.get_block_entity(pos).is_none() {
                self.containers
                    .entry(pos)
                    .or_insert_with(|| ContainerState::with_size(container_slot_count(bid)));
            }
            if bid == ids.crafter || bid == ids.dispenser || bid == ids.dropper {
                self.handle_neighbor_update(world, entities, pos, None, &mut queue)?;
            }
            if bid == ids.redstone_wire {
                self.update_wire_power_strength(world, pos, state, &mut queue)?;
                for dir in [Direction::Down, Direction::Up] {
                    Self::enqueue_neighbors(queue_ref(&mut queue), dir.offset(pos), None);
                }
                Self::enqueue_neighbors_of_neighboring_wires(world, pos, &mut queue);
            } else if bid == ids.redstone_torch || bid == ids.redstone_wall_torch {
                Self::enqueue_torch_neighbors(&mut queue, pos);
            } else if bid == ids.repeater || bid == ids.comparator {
                let should_on = if bid == ids.repeater {
                    let locked = self.diode_alternate_signal(world, pos, state, true) > 0;
                    if locked != get_bool_prop(state, "locked") {
                        world.set_block(pos, set_bool_prop(state, "locked", locked))?;
                    }
                    self.diode_input_signal(world, pos, state) > 0
                } else {
                    self.comparator_should_turn_on(world, pos, state)
                };
                if should_on {
                    self.schedule_tick(pos, bid, 1, RedstoneTickPriority::Normal);
                }
                Self::enqueue_diode_front(&mut queue, pos, state);
            } else if is_piston_id(bid) {
                self.piston_check_if_extend(world, entities, pos, state, bid);
            } else if bid == ids.tnt {
                if self.has_neighbor_signal(world, pos) {
                    self.ignite_tnt_internal(world, entities, pos, false, &mut queue)?;
                }
            } else if bid == ids.redstone_lamp {
                let lit = self.has_neighbor_signal(world, pos);
                if lit != get_bool_prop(state, "lit") {
                    world.set_block(pos, set_bool_prop(state, "lit", lit))?;
                }
            } else if is_copper_bulb_id(bid) {
                if CopperBulbBlock::check_and_flip(self, world, pos)? {
                    Self::enqueue_neighbors(&mut queue, pos, None);
                }
            } else if bid == ids.hopper {
                self.containers
                    .entry(pos)
                    .or_insert_with(|| ContainerState::with_size(5));
                let should_on = !self.has_neighbor_signal(world, pos);
                if should_on != get_bool_prop(state, "enabled") {
                    world.set_block(pos, set_bool_prop(state, "enabled", should_on))?;
                }
            } else if bid == ids.observer {
                if get_bool_prop(state, "powered") && !self.has_scheduled_tick(pos, bid) {
                    let off = set_bool_prop(state, "powered", false);
                    world.set_block(pos, off)?;
                    Self::enqueue_diode_front(&mut queue, pos, off);
                }
            } else if bid == ids.redstone_block {
                Self::enqueue_neighbors(&mut queue, pos, None);
            } else if bid == ids.daylight_detector {
                self.daylight_detectors.insert(pos);
                self.update_daylight_detector(world, pos, state, &mut queue)?;
            } else if bid == ids.tripwire_hook {
                self.calculate_tripwire_state(
                    world, pos, state, false, false, -1, None, &mut queue,
                )?;
            } else if bid == ids.tripwire {
                self.tripwire_update_source(world, pos, state, &mut queue)?;
            } else if (bid == ids.lever || is_button_id(bid)) && get_bool_prop(state, "powered") {
                if let Some(conn) = face_attached_connected_dir(state) {
                    Self::enqueue_neighbors(&mut queue, conn.opposite().offset(pos), None);
                }
                if is_button_id(bid) {
                    self.schedule_tick(
                        pos,
                        bid,
                        button_press_ticks(bid),
                        RedstoneTickPriority::Normal,
                    );
                }
            }
        } else if (bid == ids.lever || is_button_id(bid))
            && get_bool_prop(state, "powered") != get_bool_prop(old_state, "powered")
            && let Some(conn) = face_attached_connected_dir(state)
                .or_else(|| face_attached_connected_dir(old_state))
        {
            Self::enqueue_neighbors(&mut queue, conn.opposite().offset(pos), None);
        }

        Self::enqueue_neighbors(&mut queue, pos, None);
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        if !self.defer_events {
            self.drain_block_events(world, entities, &mut stats)?;
        }
        Ok(stats)
    }

    pub fn on_block_removed(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        old_state: VanillaBlockState,
    ) -> Result<RedstoneStepStats, WorldError> {
        self.track_sculk(pos, VanillaBlockState::AIR);
        if state_to_block(old_state).is_some_and(is_container_block_id)
            && world.get_block(pos).ok().and_then(state_to_block) != state_to_block(old_state)
        {
            self.remove_container(pos);
        }
        let before_keys = self.scheduled_keys.len();
        self.scheduled_keys.retain(|&(p, _)| p != pos);
        if self.scheduled_keys.len() != before_keys {
            let kept: Vec<ScheduledTick> =
                self.tick_heap.drain().filter(|t| t.pos != pos).collect();
            self.tick_heap = BinaryHeap::from(kept);
        }
        self.torch_toggles.retain(|t| t.pos != pos);

        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        let ids = block_ids();

        if let Some(old_bid) = state_to_block(old_state) {
            if old_bid == ids.redstone_wire {
                Self::enqueue_neighbors(&mut queue, pos, None);
                if get_u8_prop(old_state, "power") > 0 {
                    for dir in Direction::ALL {
                        Self::enqueue_neighbors(&mut queue, dir.offset(pos), None);
                    }
                }
                Self::enqueue_neighbors_of_neighboring_wires(world, pos, &mut queue);
            } else if old_bid == ids.daylight_detector {
                self.daylight_detectors.remove(&pos);
            } else if old_bid == ids.hopper {
                self.containers.remove(&pos);
                self.hopper_cooldowns.remove(&pos);
            } else if old_bid == ids.redstone_torch || old_bid == ids.redstone_wall_torch {
                Self::enqueue_torch_neighbors(&mut queue, pos);
            } else if old_bid == ids.repeater || old_bid == ids.comparator {
                Self::enqueue_diode_front(&mut queue, pos, old_state);
                self.comparator_outputs.remove(&pos);
            } else if old_bid == ids.observer {
                if get_bool_prop(old_state, "powered") && self.has_scheduled_tick(pos, old_bid) {
                    Self::enqueue_diode_front(
                        &mut queue,
                        pos,
                        set_bool_prop(old_state, "powered", false),
                    );
                }
            } else if old_bid == ids.lever || is_button_id(old_bid) {
                if get_bool_prop(old_state, "powered") {
                    Self::enqueue_neighbors(&mut queue, pos, None);
                    if let Some(conn) = face_attached_connected_dir(old_state) {
                        Self::enqueue_neighbors(&mut queue, conn.opposite().offset(pos), None);
                    }
                }
            } else if is_pressure_plate_id(old_bid) {
                if self.pressure_plate_signal(old_state, old_bid) > 0 {
                    Self::enqueue_neighbors(&mut queue, pos, None);
                    Self::enqueue_neighbors(&mut queue, Direction::Down.offset(pos), None);
                }
            } else if old_bid == ids.tripwire_hook {
                let attached = get_bool_prop(old_state, "attached");
                let powered = get_bool_prop(old_state, "powered");
                if attached || powered {
                    self.calculate_tripwire_state(
                        world, pos, old_state, true, false, -1, None, &mut queue,
                    )?;
                }
                if powered {
                    Self::enqueue_neighbors(&mut queue, pos, None);
                    if let Some(f) = state_facing(old_state) {
                        Self::enqueue_neighbors(&mut queue, f.opposite().offset(pos), None);
                    }
                }
            } else if old_bid == ids.tripwire {
                self.tripwire_update_source(
                    world,
                    pos,
                    set_bool_prop(old_state, "powered", true),
                    &mut queue,
                )?;
            } else if old_bid == ids.piston_head {
                if let Some(facing) = state_facing(old_state) {
                    let base_pos = facing.opposite().offset(pos);
                    if let Ok(base_state) = world.get_block(base_pos)
                        && let Some(base_bid) = state_to_block(base_state)
                        && is_piston_id(base_bid)
                        && get_bool_prop(base_state, "extended")
                        && state_facing(base_state) == Some(facing)
                    {
                        world.set_block(base_pos, VanillaBlockState::AIR)?;
                        Self::enqueue_neighbors(&mut queue, base_pos, None);
                    }
                }
            } else if old_bid == ids.lectern && get_bool_prop(old_state, "powered") {
                Self::enqueue_neighbors(&mut queue, Direction::Down.offset(pos), None);
            }
        }

        Self::enqueue_neighbors(&mut queue, pos, None);
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        if !self.defer_events {
            self.drain_block_events(world, entities, &mut stats)?;
        }
        Ok(stats)
    }

    pub fn notify_neighbors_at(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<RedstoneStepStats, WorldError> {
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        Self::enqueue_neighbors(&mut queue, pos, None);
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        if !self.defer_events {
            self.drain_block_events(world, entities, &mut stats)?;
        }
        Ok(stats)
    }

    pub fn notify_neighbor(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        from_dir: Direction,
    ) -> Result<RedstoneStepStats, WorldError> {
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        queue.push_back((pos, Some(from_dir)));
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        if !self.defer_events {
            self.drain_block_events(world, entities, &mut stats)?;
        }
        Ok(stats)
    }

    fn drain_neighbor_updates(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        queue: &mut NeighborQueue,
        stats: &mut RedstoneStepStats,
    ) -> Result<(), WorldError> {
        while let Some((pos, from_dir)) = queue.pop_front() {
            let Ok(state) = world.get_block(pos) else {
                continue;
            };
            if is_air(state) {
                continue;
            }
            if stats.neighbor_updates_run >= MAX_NEIGHBOR_UPDATES {
                stats.updates_truncated = true;
                break;
            }
            stats.neighbor_updates_run += 1;
            self.handle_neighbor_update(world, entities, pos, from_dir, queue)?;
        }
        Ok(())
    }

    fn handle_neighbor_update(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        from_dir: Option<Direction>,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let Ok(state) = world.get_block(pos) else {
            return Ok(());
        };
        let Some(bid) = state_to_block(state) else {
            return Ok(());
        };
        let ids = block_ids();

        if bid == ids.redstone_wire {
            let below = world
                .get_block(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !self.wire_can_survive_on(below) {
                world.set_block(pos, VanillaBlockState::AIR)?;
                Self::enqueue_neighbors(queue, pos, None);
                Self::enqueue_neighbors_of_neighboring_wires(world, pos, queue);
            } else {
                self.update_wire_power_strength(world, pos, state, queue)?;
            }
            return Ok(());
        }

        if bid == ids.redstone_torch || bid == ids.redstone_wall_torch {
            let support_ok = if bid == ids.redstone_torch {
                let below = world
                    .get_block(Direction::Down.offset(pos))
                    .unwrap_or(VanillaBlockState::AIR);
                is_face_sturdy(below, Direction::Up)
            } else if let Some(facing) = state_facing(state) {
                let sup = world
                    .get_block(facing.opposite().offset(pos))
                    .unwrap_or(VanillaBlockState::AIR);
                is_face_sturdy(sup, facing)
            } else {
                false
            };
            if !support_ok {
                world.set_block(pos, VanillaBlockState::AIR)?;
                Self::enqueue_torch_neighbors(queue, pos);
                return Ok(());
            }

            let sig = self.torch_has_neighbor_signal(world, pos, state, bid);
            if get_bool_prop(state, "lit") == sig && !self.has_scheduled_tick(pos, bid) {
                self.schedule_tick(pos, bid, 2, RedstoneTickPriority::Normal);
            }
            return Ok(());
        }

        if bid == ids.repeater {
            let below = world
                .get_block(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !is_face_sturdy(below, Direction::Up) {
                world.set_block(pos, VanillaBlockState::AIR)?;
                Self::enqueue_neighbors(queue, pos, None);
                return Ok(());
            }
            let locked = self.diode_alternate_signal(world, pos, state, true) > 0;
            let mut cur_state = state;
            if locked != get_bool_prop(cur_state, "locked") {
                cur_state = set_bool_prop(cur_state, "locked", locked);
                world.set_block(pos, cur_state)?;
            }
            if !locked {
                let on = get_bool_prop(cur_state, "powered");
                let should_on = self.diode_input_signal(world, pos, cur_state) > 0;
                if on != should_on && !self.has_scheduled_tick(pos, bid) {
                    let priority = if self.diode_should_prioritize(world, pos, cur_state) {
                        RedstoneTickPriority::ExtremelyHigh
                    } else if on {
                        RedstoneTickPriority::VeryHigh
                    } else {
                        RedstoneTickPriority::High
                    };
                    let delay = u32::from(get_u8_prop(cur_state, "delay").clamp(1, 4)) * 2;
                    self.schedule_tick(pos, bid, delay, priority);
                }
            }
            return Ok(());
        }

        if bid == ids.comparator {
            let below = world
                .get_block(Direction::Down.offset(pos))
                .unwrap_or(VanillaBlockState::AIR);
            if !is_face_sturdy(below, Direction::Up) {
                world.set_block(pos, VanillaBlockState::AIR)?;
                self.comparator_outputs.remove(&pos);
                Self::enqueue_neighbors(queue, pos, None);
                return Ok(());
            }
            if !self.has_scheduled_tick(pos, bid) {
                let out_val = self.comparator_calculate_output(world, pos, state);
                let old_val = self.get_comparator_signal(pos);
                if out_val != old_val
                    || get_bool_prop(state, "powered")
                        != self.comparator_should_turn_on(world, pos, state)
                {
                    let priority = if self.diode_should_prioritize(world, pos, state) {
                        RedstoneTickPriority::High
                    } else {
                        RedstoneTickPriority::Normal
                    };
                    self.schedule_tick(pos, bid, 2, priority);
                }
            }
            return Ok(());
        }

        if is_piston_id(bid) {
            self.piston_check_if_extend(world, entities, pos, state, bid);
            return Ok(());
        }

        if bid == ids.observer {
            if let Some(from) = from_dir
                && state_facing(state) == Some(from)
                && !get_bool_prop(state, "powered")
                && !self.has_scheduled_tick(pos, bid)
            {
                self.schedule_tick(pos, bid, 2, RedstoneTickPriority::Normal);
            }
            return Ok(());
        }

        if bid == ids.dispenser || bid == ids.dropper || bid == ids.crafter {
            let should_trigger = if bid == ids.crafter {
                self.has_neighbor_signal(world, pos)
            } else {
                self.has_quasi_connectivity_signal(world, pos)
            };
            let is_triggered = get_bool_prop(state, "triggered");
            if should_trigger && !is_triggered {
                self.schedule_tick(pos, bid, 4, RedstoneTickPriority::Normal);
                world.set_block(pos, set_bool_prop(state, "triggered", true))?;
            } else if !should_trigger && is_triggered {
                world.set_block(pos, set_bool_prop(state, "triggered", false))?;
            }
            return Ok(());
        }

        if bid == ids.hopper {
            let should_on = !self.has_neighbor_signal(world, pos);
            if should_on != get_bool_prop(state, "enabled") {
                world.set_block(pos, set_bool_prop(state, "enabled", should_on))?;
            }
            return Ok(());
        }

        if bid == ids.tnt {
            if self.has_neighbor_signal(world, pos) || self.has_adjacent_fire(world, pos) {
                self.ignite_tnt_internal(world, entities, pos, false, queue)?;
            }
            return Ok(());
        }

        if bid == ids.redstone_lamp {
            let is_lit = get_bool_prop(state, "lit");
            let sig = self.has_neighbor_signal(world, pos);
            if is_lit != sig {
                if is_lit {
                    self.schedule_tick(pos, bid, 4, RedstoneTickPriority::Normal);
                } else {
                    world.set_block(pos, set_bool_prop(state, "lit", true))?;
                }
            }
            return Ok(());
        }

        if is_copper_bulb_id(bid) {
            if CopperBulbBlock::check_and_flip(self, world, pos)? {
                Self::enqueue_neighbors(queue, pos, None);
            }
            return Ok(());
        }

        if is_door_id(bid) {
            let half = get_property(state, "half");
            let other_pos = if half == Some("lower") {
                Direction::Up.offset(pos)
            } else {
                Direction::Down.offset(pos)
            };
            let signal =
                self.has_neighbor_signal(world, pos) || self.has_neighbor_signal(world, other_pos);
            if signal != get_bool_prop(state, "powered") {
                let updated =
                    set_bool_prop(set_bool_prop(state, "powered", signal), "open", signal);
                world.set_block(pos, updated)?;
                if let Ok(other_state) = world.get_block(other_pos)
                    && state_to_block(other_state) == Some(bid)
                {
                    let other_updated = set_bool_prop(
                        set_bool_prop(other_state, "powered", signal),
                        "open",
                        signal,
                    );
                    world.set_block(other_pos, other_updated)?;
                }
            }
            return Ok(());
        }

        if is_trapdoor_id(bid) {
            let signal = self.has_neighbor_signal(world, pos);
            if signal != get_bool_prop(state, "powered") {
                let updated =
                    set_bool_prop(set_bool_prop(state, "powered", signal), "open", signal);
                world.set_block(pos, updated)?;
            }
            return Ok(());
        }

        if is_fence_gate_id(bid) {
            let signal = self.has_neighbor_signal(world, pos);
            if signal != get_bool_prop(state, "powered") {
                let updated =
                    set_bool_prop(set_bool_prop(state, "powered", signal), "open", signal);
                world.set_block(pos, updated)?;
            }
            return Ok(());
        }

        if bid == ids.powered_rail || bid == ids.activator_rail {
            self.update_powered_rail_state(world, pos, state, bid, queue)?;
            return Ok(());
        }

        if bid == ids.note_block {
            self.update_note_block_instrument_and_power(world, entities, pos, state)?;
            return Ok(());
        }

        if bid == ids.bell {
            let signal = self.has_neighbor_signal(world, pos);
            if signal != get_bool_prop(state, "powered") {
                if signal {
                    self.emit_bell_ring(world, entities, pos, state);
                }
                world.set_block(pos, set_bool_prop(state, "powered", signal))?;
            }
            return Ok(());
        }

        if bid == ids.piston_head
            && let Some(facing) = state_facing(state)
        {
            let base_pos = facing.opposite().offset(pos);
            if let Ok(base_state) = world.get_block(base_pos) {
                if let Some(base_bid) = state_to_block(base_state)
                    && is_piston_id(base_bid)
                    && get_bool_prop(base_state, "extended")
                    && state_facing(base_state) == Some(facing)
                {
                    queue.push_back((base_pos, Some(facing)));
                } else if state_to_block(base_state) != Some(ids.moving_piston) {
                    world.set_block(pos, VanillaBlockState::AIR)?;
                    Self::enqueue_neighbors(queue, pos, None);
                }
            }
        }
        Ok(())
    }

    fn torch_has_neighbor_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
    ) -> bool {
        if bid == block_ids().redstone_torch {
            self.has_signal(world, Direction::Down.offset(pos), Direction::Down)
        } else if let Some(facing) = state_facing(state) {
            let opp = facing.opposite();
            self.has_signal(world, opp.offset(pos), opp)
        } else {
            false
        }
    }

    fn is_torch_burned_out(&mut self, pos: BlockPos, add_toggle: bool) -> bool {
        while let Some(front) = self.torch_toggles.front() {
            if self.current_tick.saturating_sub(front.when) > TORCH_BURNOUT_WINDOW_TICKS {
                self.torch_toggles.pop_front();
            } else {
                break;
            }
        }
        if add_toggle {
            self.torch_toggles.push_back(TorchToggle {
                pos,
                when: self.current_tick,
            });
        }
        let count = self.torch_toggles.iter().filter(|t| t.pos == pos).count();
        count >= TORCH_BURNOUT_MAX_TOGGLES
    }

    fn has_adjacent_fire(&self, world: &dyn WorldAccess, pos: BlockPos) -> bool {
        let ids = block_ids();
        for dir in Direction::ALL {
            if let Ok(st) = world.get_block(dir.offset(pos))
                && let Some(bid) = state_to_block(st)
                && (bid == ids.fire || bid == ids.soul_fire || bid == ids.lava)
            {
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // Tick Execution (Scheduled Ticks, Moving Pistons, Hoppers, Daylight, TNT)
    // -----------------------------------------------------------------------

    /// Advances the redstone simulation by 1 game tick.
    pub fn tick(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
    ) -> Result<RedstoneStepStats, WorldError> {
        self.current_tick = self.current_tick.saturating_add(1);
        let mut stats = RedstoneStepStats::default();
        let mut neighbor_queue = NeighborQueue::new();

        self.drain_block_events(world, entities, &mut stats)?;
        let done: Vec<_> = self
            .crafting_until
            .iter()
            .filter(|&(_, &t)| t <= self.current_tick)
            .map(|(&p, _)| p)
            .collect();
        for p in done {
            self.crafting_until.remove(&p);
            if let Ok(st) = world.get_block(p)
                && get_bool_prop(st, "crafting")
            {
                world.set_block(p, set_bool_prop(st, "crafting", false))?;
            }
        }
        self.tick_sculk(world, entities, &mut neighbor_queue)?;
        // 1. Advance active moving pistons (2-tick stroke -> final_tick on progress >= 1.0).
        self.tick_moving_pistons(world, &mut neighbor_queue)?;

        // 2. Process scheduled redstone block ticks due at `<= self.current_tick`.
        while let Some(top) = self.tick_heap.peek() {
            if top.target_tick > self.current_tick {
                break;
            }
            if stats.scheduled_ticks_run >= MAX_REDSTONE_TICKS_PER_TICK {
                stats.ticks_truncated = true;
                break;
            }
            let Some(tick) = self.tick_heap.pop() else {
                break;
            };
            self.scheduled_keys.remove(&(tick.pos, tick.block));
            stats.scheduled_ticks_run += 1;

            self.execute_scheduled_tick(world, entities, &tick, &mut neighbor_queue)?;
        }

        // 3. Tick active hoppers (8-tick transfer cooldown).
        self.tick_hoppers(world, entities, &mut neighbor_queue)?;

        // 4. Periodically update daylight detectors every 20 ticks.
        if self.current_tick.is_multiple_of(20) {
            self.tick_daylight_detectors(world, &mut neighbor_queue)?;
        }

        // 5. Tick primed TNT fuses -> explosion at fuse == 0.
        self.tick_primed_tnt(world, entities)?;

        // 6. Drain neighbor updates & pending piston block events.
        self.drain_neighbor_updates(world, entities, &mut neighbor_queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(stats)
    }

    fn execute_scheduled_tick(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        tick: &ScheduledTick,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let Ok(state) = world.get_block(tick.pos) else {
            return Ok(());
        };
        let Some(bid) = state_to_block(state) else {
            return Ok(());
        };
        if bid != tick.block {
            return Ok(());
        }
        if bid == block_ids().crafter {
            return self.craft(world, entities, tick.pos, state, queue);
        }
        if matches!(
            block_name(bid),
            "sculk_sensor" | "calibrated_sculk_sensor" | "sculk_catalyst" | "sculk_shrieker"
        ) {
            return self.finish_sculk(world, tick.pos, state, bid, queue);
        }
        let ids = block_ids();

        if bid == ids.redstone_torch || bid == ids.redstone_wall_torch {
            let neighbor_signal = self.torch_has_neighbor_signal(world, tick.pos, state, bid);
            let lit = get_bool_prop(state, "lit");
            if lit {
                if neighbor_signal {
                    world.set_block(tick.pos, set_bool_prop(state, "lit", false))?;
                    Self::enqueue_torch_neighbors(queue, tick.pos);
                    if self.is_torch_burned_out(tick.pos, true) {
                        entities.emit_level_event(tick.pos, 1502, 0);
                        self.events
                            .push(RedstoneEvent::TorchBurnout { pos: tick.pos });
                        self.schedule_tick(
                            tick.pos,
                            bid,
                            TORCH_BURNOUT_RESTART_DELAY,
                            RedstoneTickPriority::Normal,
                        );
                    }
                }
            } else if !neighbor_signal && !self.is_torch_burned_out(tick.pos, false) {
                world.set_block(tick.pos, set_bool_prop(state, "lit", true))?;
                Self::enqueue_torch_neighbors(queue, tick.pos);
            }
            return Ok(());
        }

        if bid == ids.repeater {
            let locked = self.diode_alternate_signal(world, tick.pos, state, true) > 0;
            if !locked {
                let on = get_bool_prop(state, "powered");
                let should_on = self.diode_input_signal(world, tick.pos, state) > 0;
                if on && !should_on {
                    world.set_block(tick.pos, set_bool_prop(state, "powered", false))?;
                    Self::enqueue_diode_front(queue, tick.pos, state);
                } else if !on {
                    world.set_block(tick.pos, set_bool_prop(state, "powered", true))?;
                    Self::enqueue_diode_front(queue, tick.pos, state);
                    if !should_on {
                        let delay = u32::from(get_u8_prop(state, "delay").clamp(1, 4)) * 2;
                        self.schedule_tick(tick.pos, bid, delay, RedstoneTickPriority::VeryHigh);
                    }
                }
            }
            return Ok(());
        }

        if bid == ids.comparator {
            self.refresh_comparator_output(world, tick.pos, state, queue)?;
            return Ok(());
        }

        if bid == ids.observer {
            if get_bool_prop(state, "powered") {
                world.set_block(tick.pos, set_bool_prop(state, "powered", false))?;
            } else {
                world.set_block(tick.pos, set_bool_prop(state, "powered", true))?;
                self.schedule_tick(tick.pos, bid, 2, RedstoneTickPriority::Normal);
            }
            Self::enqueue_diode_front(queue, tick.pos, state);
            return Ok(());
        }

        if bid == ids.dispenser || bid == ids.dropper {
            self.dispense_from(world, entities, tick.pos, state, bid == ids.dropper, queue)?;
            return Ok(());
        }

        if bid == ids.redstone_lamp {
            if get_bool_prop(state, "lit") && !self.has_neighbor_signal(world, tick.pos) {
                world.set_block(tick.pos, set_bool_prop(state, "lit", false))?;
            }
            return Ok(());
        }

        if is_button_id(bid) {
            if get_bool_prop(state, "powered") {
                world.set_block(tick.pos, set_bool_prop(state, "powered", false))?;
                Self::enqueue_neighbors(queue, tick.pos, None);
                if let Some(conn) = face_attached_connected_dir(state) {
                    Self::enqueue_neighbors(queue, conn.opposite().offset(tick.pos), None);
                }
            }
            return Ok(());
        }

        if is_pressure_plate_id(bid) {
            let sig = self.pressure_plate_signal(state, bid);
            if sig > 0 {
                let reset = if bid == ids.light_weighted_pressure_plate
                    || bid == ids.heavy_weighted_pressure_plate
                {
                    set_u8_prop(state, "power", 0)
                } else {
                    set_bool_prop(state, "powered", false)
                };
                world.set_block(tick.pos, reset)?;
                Self::enqueue_neighbors(queue, tick.pos, None);
                Self::enqueue_neighbors(queue, Direction::Down.offset(tick.pos), None);
            }
            return Ok(());
        }

        if bid == ids.detector_rail {
            if get_bool_prop(state, "powered") {
                world.set_block(tick.pos, set_bool_prop(state, "powered", false))?;
                Self::enqueue_neighbors(queue, tick.pos, None);
                Self::enqueue_neighbors(queue, Direction::Down.offset(tick.pos), None);
            }
            return Ok(());
        }

        if bid == ids.target {
            if get_u8_prop(state, "power") > 0 {
                world.set_block(tick.pos, set_u8_prop(state, "power", 0))?;
                Self::enqueue_neighbors(queue, tick.pos, None);
            }
            return Ok(());
        }

        if bid == ids.lectern {
            if get_bool_prop(state, "powered") {
                world.set_block(tick.pos, set_bool_prop(state, "powered", false))?;
                Self::enqueue_neighbors(queue, Direction::Down.offset(tick.pos), None);
            }
            return Ok(());
        }

        if bid == ids.tripwire_hook {
            self.calculate_tripwire_state(world, tick.pos, state, false, true, -1, None, queue)?;
            return Ok(());
        }

        if bid == ids.tripwire && get_bool_prop(state, "powered") {
            world.set_block(tick.pos, set_bool_prop(state, "powered", false))?;
            self.tripwire_update_source(
                world,
                tick.pos,
                set_bool_prop(state, "powered", false),
                queue,
            )?;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Pistons & Moving Pistons
    // -----------------------------------------------------------------------

    fn piston_check_if_extend(
        &mut self,
        world: &dyn WorldAccess,
        _entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
    ) {
        let Some(direction) = state_facing(state) else {
            return;
        };
        let extend = self.piston_has_neighbor_signal(world, pos, direction);
        let is_extended = get_bool_prop(state, "extended");

        if extend && !is_extended {
            if PistonStructureResolver::resolve(world, pos, direction, true).is_some() {
                let param = direction.to_3d_data_value();
                self.queue_piston_event(PendingBlockEvent {
                    pos,
                    block: bid,
                    event_id: 0,
                    param,
                });
            }
        } else if !extend && is_extended {
            let two_pos = direction.offset_by(pos, 2);
            let mut event_id = 1_u8;
            if let Ok(pushed_state) = world.get_block(two_pos)
                && state_to_block(pushed_state) == Some(block_ids().moving_piston)
                && state_facing(pushed_state) == Some(direction)
                && let Some(moving) = self.moving_pistons.get(&two_pos)
                && moving.extending
                && moving.progress <= 0.5
            {
                event_id = 2;
            }
            let param = direction.to_3d_data_value();
            self.queue_piston_event(PendingBlockEvent {
                pos,
                block: bid,
                event_id,
                param,
            });
        }
    }

    fn drain_block_events(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        stats: &mut RedstoneStepStats,
    ) -> Result<(), WorldError> {
        let mut queue = NeighborQueue::new();
        while stats.block_events_run < MAX_NEIGHBOR_UPDATES
            && let Some(ev) = self.pending_block_events.pop_front()
        {
            stats.block_events_run += 1;
            let Ok(state) = world.get_block(ev.pos) else {
                continue;
            };
            let Some(bid) = state_to_block(state) else {
                continue;
            };
            if bid != ev.block || !is_piston_id(bid) {
                continue;
            }
            self.trigger_piston_event(
                world,
                entities,
                ev.pos,
                state,
                bid,
                ev.event_id,
                ev.param,
                &mut queue,
            )?;
        }
        if !queue.is_empty() {
            self.drain_neighbor_updates(world, entities, &mut queue, stats)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn trigger_piston_event(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        event_id: u8,
        param: u8,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let ids = block_ids();
        let is_sticky = bid == ids.sticky_piston;
        let Some(direction) = state_facing(state) else {
            return Ok(());
        };
        let extend = self.piston_has_neighbor_signal(world, pos, direction);
        if extend && (event_id == 1 || event_id == 2) {
            world.set_block(pos, set_bool_prop(state, "extended", true))?;
            return Ok(());
        }
        if !extend && event_id == 0 {
            return Ok(());
        }

        if event_id == 0 {
            if let Some(moved_count) =
                self.move_blocks(world, entities, pos, direction, true, is_sticky, queue)?
            {
                world.set_block(pos, set_bool_prop(state, "extended", true))?;
                entities.emit_block_event(pos, event_id, param);
                self.events.push(RedstoneEvent::PistonExtended {
                    pos,
                    direction,
                    moved_blocks: moved_count,
                });
            }
        } else if event_id == 1 || event_id == 2 {
            let arm_pos = direction.offset(pos);
            if let Some(moving) = self.moving_pistons.remove(&arm_pos) {
                self.finish_moving_piston(world, moving, queue)?;
            }

            let moving_state = Self::make_moving_piston_state(direction, is_sticky);
            let moved_base = set_bool_prop(
                with_property(
                    default_state(bid).unwrap_or(state),
                    "facing",
                    Direction::from_3d_data_value(param).as_str(),
                )
                .unwrap_or(state),
                "extended",
                false,
            );
            world.set_block(pos, moving_state)?;
            self.moving_pistons.insert(
                pos,
                MovingPistonState {
                    pos,
                    moved_state: moved_base,
                    direction,
                    extending: false,
                    is_source_piston: true,
                    progress: 0.0,
                },
            );
            Self::enqueue_neighbors(queue, pos, None);

            let mut pulled_count = 0_usize;
            if is_sticky {
                let two_pos = direction.offset_by(pos, 2);
                let mut piston_piece = false;
                if let Some(moving) = self.moving_pistons.get(&two_pos).copied()
                    && moving.direction == direction
                    && moving.extending
                {
                    self.moving_pistons.remove(&two_pos);
                    self.finish_moving_piston(world, moving, queue)?;
                    world.set_block(arm_pos, VanillaBlockState::AIR)?;
                    piston_piece = true;
                }
                if !piston_piece {
                    let two_state = world.get_block(two_pos).unwrap_or(VanillaBlockState::AIR);
                    if event_id == 1
                        && !is_air(two_state)
                        && PistonStructureResolver::is_pushable(
                            world,
                            two_state,
                            two_pos,
                            direction.opposite(),
                            false,
                            direction,
                        )
                        && (blocks::piston_behavior(two_state) == PistonBehavior::PushPull
                            || state_to_block(two_state).is_some_and(is_piston_id))
                    {
                        pulled_count = self
                            .move_blocks(world, entities, pos, direction, false, is_sticky, queue)?
                            .unwrap_or(0);
                    } else if state_to_block(
                        world.get_block(arm_pos).unwrap_or(VanillaBlockState::AIR),
                    ) == Some(ids.piston_head)
                    {
                        world.set_block(arm_pos, VanillaBlockState::AIR)?;
                    }
                }
            } else if state_to_block(world.get_block(arm_pos).unwrap_or(VanillaBlockState::AIR))
                == Some(ids.piston_head)
            {
                world.set_block(arm_pos, VanillaBlockState::AIR)?;
            }

            entities.emit_block_event(pos, event_id, param);
            self.events.push(RedstoneEvent::PistonRetracted {
                pos,
                direction,
                pulled_blocks: pulled_count,
            });
        }
        Ok(())
    }

    fn make_moving_piston_state(direction: Direction, is_sticky: bool) -> VanillaBlockState {
        let base = default_state(block_ids().moving_piston).unwrap_or(VanillaBlockState::AIR);
        let s1 = with_property(base, "facing", direction.as_str()).unwrap_or(base);
        with_property(s1, "type", if is_sticky { "sticky" } else { "normal" }).unwrap_or(s1)
    }

    fn make_piston_head_state(direction: Direction, is_sticky: bool) -> VanillaBlockState {
        let base = default_state(block_ids().piston_head).unwrap_or(VanillaBlockState::AIR);
        let s1 = with_property(base, "facing", direction.as_str()).unwrap_or(base);
        with_property(s1, "type", if is_sticky { "sticky" } else { "normal" }).unwrap_or(s1)
    }

    #[allow(clippy::too_many_arguments)]
    fn move_blocks(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        piston_pos: BlockPos,
        direction: Direction,
        extending: bool,
        is_sticky: bool,
        queue: &mut NeighborQueue,
    ) -> Result<Option<usize>, WorldError> {
        let arm_pos = direction.offset(piston_pos);
        if !extending
            && state_to_block(world.get_block(arm_pos).unwrap_or(VanillaBlockState::AIR))
                == Some(block_ids().piston_head)
        {
            world.set_block(arm_pos, VanillaBlockState::AIR)?;
        }

        let Some(plan) = PistonStructureResolver::resolve(world, piston_pos, direction, extending)
        else {
            return Ok(None);
        };

        let mut delete_after_move: HashMap<BlockPos, VanillaBlockState> = HashMap::new();
        let mut to_push_states: Vec<VanillaBlockState> = Vec::with_capacity(plan.to_push.len());
        for &p in &plan.to_push {
            let st = world.get_block(p).unwrap_or(VanillaBlockState::AIR);
            to_push_states.push(st);
            delete_after_move.insert(p, st);
        }

        // Destroy popped blocks in reverse order.
        for &destroy_pos in plan.to_destroy.iter().rev() {
            let st = world
                .get_block(destroy_pos)
                .unwrap_or(VanillaBlockState::AIR);
            if world.block_drops_enabled()
                && let Some(bid) = state_to_block(st)
                && let Some(item_id) = blocks::block_to_item(bid)
                && item_id != VanillaItemId::AIR
            {
                let _ = entities.spawn_item(
                    [
                        f64::from(destroy_pos.x) + 0.5,
                        f64::from(destroy_pos.y) + 0.5,
                        f64::from(destroy_pos.z) + 0.5,
                    ],
                    item_id,
                    1,
                );
            }
            world.set_block(destroy_pos, VanillaBlockState::AIR)?;
            Self::enqueue_neighbors(queue, destroy_pos, None);
        }

        // Move pushed blocks into `moving_piston` entities at destination positions.
        let moving_base = Self::make_moving_piston_state(direction, false);
        for (idx, &src_pos) in plan.to_push.iter().enumerate().rev() {
            let dst_pos = plan.push_direction.offset(src_pos);
            delete_after_move.remove(&dst_pos);
            world.set_block(dst_pos, moving_base)?;
            self.moving_pistons.insert(
                dst_pos,
                MovingPistonState {
                    pos: dst_pos,
                    moved_state: to_push_states[idx],
                    direction,
                    extending,
                    is_source_piston: false,
                    progress: 0.0,
                },
            );
        }

        if extending {
            let head_state = Self::make_piston_head_state(direction, is_sticky);
            let moving_head = Self::make_moving_piston_state(direction, is_sticky);
            delete_after_move.remove(&arm_pos);
            world.set_block(arm_pos, moving_head)?;
            self.moving_pistons.insert(
                arm_pos,
                MovingPistonState {
                    pos: arm_pos,
                    moved_state: head_state,
                    direction,
                    extending: true,
                    is_source_piston: true,
                    progress: 0.0,
                },
            );
        }

        for vacated in delete_after_move.keys() {
            world.set_block(*vacated, VanillaBlockState::AIR)?;
        }

        for &p in plan.to_push.iter().rev() {
            Self::enqueue_neighbors(queue, p, None);
        }
        if extending {
            Self::enqueue_neighbors(queue, arm_pos, None);
        }

        Ok(Some(plan.to_push.len()))
    }

    fn tick_moving_pistons(
        &mut self,
        world: &mut dyn WorldAccess,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let keys: Vec<BlockPos> = self.moving_pistons.keys().copied().collect();
        for pos in keys {
            let Some(mut mp) = self.moving_pistons.remove(&pos) else {
                continue;
            };
            let next_progress = mp.progress + 0.5;
            if next_progress >= 1.0 {
                self.finish_moving_piston(world, mp, queue)?;
            } else {
                mp.progress = next_progress;
                self.moving_pistons.insert(pos, mp);
            }
        }
        Ok(())
    }

    fn finish_moving_piston(
        &self,
        world: &mut dyn WorldAccess,
        mp: MovingPistonState,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        if state_to_block(world.get_block(mp.pos).unwrap_or(VanillaBlockState::AIR))
            == Some(block_ids().moving_piston)
        {
            world.set_block(mp.pos, mp.moved_state)?;
            Self::enqueue_neighbors(queue, mp.pos, None);
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Dispensers & Droppers
    // -----------------------------------------------------------------------

    fn dispense_from(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        is_dropper: bool,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let Some(facing) = state_facing(state) else {
            return Ok(());
        };
        let slot_idx = {
            let Some(container) = self.containers.get(&pos) else {
                entities.emit_level_event(pos, 1001, 0);
                self.dispenser_actions
                    .push(DispenserAction::FailedEmpty { pos });
                return Ok(());
            };
            let mut non_empty = Vec::new();
            for (idx, slot) in container.slots.iter().enumerate() {
                if matches!(slot,Some((_, c)) if *c>0)
                    && (!self.protected.contains(&(pos, idx))
                        || self.automation.inputs.contains_key(&(pos, idx))
                        || self.moved_stacks.contains_key(&(pos, idx))
                        || (!is_dropper && self.tool_damage.contains_key(&(pos, idx))))
                {
                    non_empty.push(idx);
                }
            }
            if non_empty.is_empty() {
                None
            } else {
                let pick = self.next_rand_usize(non_empty.len());
                Some(non_empty[pick])
            }
        };

        let Some(slot) = slot_idx else {
            entities.emit_level_event(pos, 1001, 0);
            self.dispenser_actions
                .push(DispenserAction::FailedEmpty { pos });
            return Ok(());
        };

        let Some((item_id, count)) = self
            .containers
            .get(&pos)
            .and_then(|c| c.slots.get(slot).copied().flatten())
        else {
            return Ok(());
        };

        let target = facing.offset(pos);
        let origin = self
            .moved_stacks
            .get(&(pos, slot))
            .copied()
            .unwrap_or(StackOrigin::Slot(pos, slot));

        if is_dropper {
            if let Ok(target_state) = world.get_block(target)
                && state_to_block(target_state).is_some_and(is_container_block_id)
                && self.containers.contains_key(&target)
            {
                if self.move_one(world, (pos, slot), target, item_id, facing.opposite()) {
                    self.shrink_container_slot(pos, slot, 1);
                    self.dispenser_actions
                        .push(DispenserAction::ItemTransferred {
                            from: pos,
                            to: target,
                            item: item_id,
                        });
                }
                return Ok(());
            }
            self.shrink_container_slot(pos, slot, 1);
            let eid = entities.spawn_item(
                [
                    f64::from(target.x) + 0.5,
                    f64::from(target.y) + 0.5,
                    f64::from(target.z) + 0.5,
                ],
                item_id,
                1,
            )?;
            self.record_ejection(eid, origin);
            entities.emit_level_event(pos, 1000, 0);
            self.dispenser_actions.push(DispenserAction::ItemDropped {
                pos,
                item: item_id,
                count: 1,
            });
            return Ok(());
        }

        // Dispenser special behaviors
        let items_ref = item_ids();
        let ids = block_ids();

        let name = items::item_name(item_id).unwrap_or("");
        let at = [
            f64::from(target.x) + 0.5,
            f64::from(target.y),
            f64::from(target.z) + 0.5,
        ];
        if let Some(armor) = items::item_meta(item_id).and_then(|m| m.equip_slot)
            && let Some(player) = self.automation.empty_armor.remove(&(target, armor))
        {
            self.automation
                .empty_armor
                .retain(|&(_, slot), id| *id != player || slot != armor);
            self.automation.equipped.push((player, armor, origin));
            self.shrink_container_slot(pos, slot, 1);
            self.player_event(target, "equip", player);
            return Ok(());
        }
        if name == "potion"
            && facing != Direction::Down
            && self
                .automation
                .inputs
                .get(&(pos, slot))
                .and_then(|s| s.potion)
                == Some(crate::combat_effects::PotionId::WATER)
            && ironleaf_model::tags::has_block_tag(world.get_block(target)?, "convertible_to_mud")
            && let Some(mud) = blocks::default_state_by_name("mud")
            && let Some(bottle) = items::item_from_name("glass_bottle")
        {
            world.set_block(target, mud)?;
            self.replace_or_consume_slot(pos, slot, count, bottle, entities, at);
            Self::enqueue_neighbors(queue, target, None);
            self.game_event(target, "fluid_place", false);
            return Ok(());
        }
        if name == "bucket" || name.ends_with("_bucket") {
            use crate::fluids::{CardinalDirection as Face, FluidTickQueue, use_bucket};
            let face = match facing {
                Direction::Down => Face::Down,
                Direction::Up => Face::Up,
                Direction::West => Face::West,
                Direction::East => Face::East,
                Direction::North => Face::North,
                Direction::South => Face::South,
            };
            // use_bucket also forwards fluid deadlines through WorldAccess.
            let result = use_bucket(
                world,
                entities,
                &mut FluidTickQueue::new(),
                item_id,
                if name == "bucket" { target } else { pos },
                face,
                false,
                self.current_tick,
            )?;
            if result.success {
                self.replace_or_consume_slot(pos, slot, count, result.result_item, entities, at);
                if result.spawned_mob.is_some()
                    && let Some(mob) = name.strip_suffix("_bucket")
                {
                    entities.spawn_dispensed_entity(at, mob);
                }
                if name == "bucket" {
                    self.dispenser_actions.push(DispenserAction::FluidPickedUp {
                        target,
                        filled_bucket: result.result_item,
                    });
                } else if let Some(&(_, state)) = result.changed_blocks.first() {
                    self.dispenser_actions
                        .push(DispenserAction::FluidPlaced { target, state });
                }
                Self::enqueue_neighbors(queue, target, None);
                return Ok(());
            }
        } else if let Some(mob) = name
            .strip_suffix("_spawn_egg")
            .or_else(|| (name == "armor_stand").then_some(name))
        {
            if entities.spawn_dispensed_entity(at, mob) {
                self.shrink_container_slot(pos, slot, 1);
            } else {
                entities.emit_level_event(pos, 1001, 0);
            }
            return Ok(());
        } else if name.ends_with("minecart") || name.ends_with("_boat") || name.ends_with("_raft") {
            let valid = |s| {
                if name.ends_with("minecart") {
                    ironleaf_model::tags::has_block_tag(s, "rails")
                } else {
                    blocks::fluid_at(s).is_some_and(|(f, _, _)| f.is_water())
                }
            };
            let state = world.get_block(target)?;
            if (valid(state)
                || (is_air(state)
                    && world
                        .get_block(Direction::Down.offset(target))
                        .is_ok_and(valid)))
                && entities.spawn_dispensed_entity(at, name)
            {
                self.shrink_container_slot(pos, slot, 1);
                return Ok(());
            }
        } else if name == "glass_bottle" || name == "shears" {
            let s = world.get_block(target)?;
            if get_property(s, "honey_level") == Some("5")
                && let Some(empty) = with_property(s, "honey_level", "0")
            {
                world.set_block(target, empty)?;
                if name == "shears"
                    && let Some(comb) = items::item_from_name("honeycomb")
                {
                    entities.spawn_item(at, comb, 3)?;
                    self.wear_tool(pos, slot, item_id);
                } else if let Some(bottle) = items::item_from_name("honey_bottle") {
                    self.replace_or_consume_slot(pos, slot, count, bottle, entities, at);
                }
                Self::enqueue_neighbors(queue, target, None);
                return Ok(());
            }
            if name == "glass_bottle"
                && blocks::fluid_at(s).is_some_and(|(f, _, _)| f.is_water())
                && let Some(water) = items::item_from_name("potion")
            {
                self.replace_or_consume_slot(pos, slot, count, water, entities, at);
                return Ok(());
            }
            if name == "shears" {
                if entities.shear_at(target, self.next_rand_u64()) {
                    self.wear_tool(pos, slot, item_id);
                    self.game_event(target, "shear", false);
                } else {
                    entities.emit_level_event(pos, 1001, 0);
                }
                return Ok(());
            }
        } else if name.ends_with("shulker_box")
            || matches!(name, "carved_pumpkin" | "wither_skeleton_skull")
        {
            if let Some(block) = items::placed_block(item_id).and_then(default_state)
                && is_replaceable(world.get_block(target)?)
            {
                world.set_block(
                    target,
                    with_property(block, "facing", facing.as_str()).unwrap_or(block),
                )?;
                if name.ends_with("shulker_box")
                    && self.automation.placed.len() < MAX_REDSTONE_TICKS_PER_TICK
                {
                    self.automation.placed.push((target, origin));
                }
                self.shrink_container_slot(pos, slot, 1);
                Self::enqueue_neighbors(queue, target, None);
            } else {
                entities.emit_level_event(pos, 1001, 0);
            }
            return Ok(());
        } else if Some(item_id) == items_ref.tnt {
            self.shrink_container_slot(pos, slot, 1);
            self.spawn_primed_tnt(entities, target, TNT_FUSE_TICKS);
            self.dispenser_actions
                .push(DispenserAction::TntDispensed { target });
            return Ok(());
        } else if Some(item_id) == items_ref.flint_and_steel {
            let target_state = world.get_block(target).unwrap_or(VanillaBlockState::AIR);
            if get_property(target_state, "lit") == Some("false")
                && !blocks::is_waterlogged(target_state)
                && (ironleaf_model::tags::has_block_tag(target_state, "candles")
                    || ironleaf_model::tags::has_block_tag(target_state, "campfires")
                    || ironleaf_model::tags::has_block_tag(target_state, "candle_cakes"))
            {
                world.set_block(target, set_bool_prop(target_state, "lit", true))?;
                Self::enqueue_neighbors(queue, target, None);
                self.dispenser_actions
                    .push(DispenserAction::FireStarted { target });
                self.wear_tool(pos, slot, item_id);
                return Ok(());
            }
            if state_to_block(target_state) == Some(ids.tnt) {
                self.ignite_tnt_internal(world, entities, target, false, queue)?;
                self.dispenser_actions
                    .push(DispenserAction::FireStarted { target });
                self.wear_tool(pos, slot, item_id);
                return Ok(());
            } else if is_air(target_state) {
                let below = world
                    .get_block(Direction::Down.offset(target))
                    .unwrap_or(VanillaBlockState::AIR);
                if is_face_sturdy(below, Direction::Up) {
                    let fire_state = default_state(ids.fire).unwrap_or(VanillaBlockState::AIR);
                    world.set_block(target, fire_state)?;
                    Self::enqueue_neighbors(queue, target, None);
                    self.dispenser_actions
                        .push(DispenserAction::FireStarted { target });
                    self.wear_tool(pos, slot, item_id);
                    return Ok(());
                }
            }
            entities.emit_level_event(pos, 1001, 0);
            return Ok(());
        } else if Some(item_id) == items_ref.bone_meal {
            let target_state = world.get_block(target).unwrap_or(VanillaBlockState::AIR);
            if let Some(grown) = self.try_grow_crop_with_bonemeal(target_state) {
                world.set_block(target, grown)?;
                self.shrink_container_slot(pos, slot, 1);
                entities.emit_level_event(target, 1505, 15);
                self.dispenser_actions
                    .push(DispenserAction::BoneMealApplied { target });
                return Ok(());
            }
            entities.emit_level_event(pos, 1001, 0);
            return Ok(());
        } else if Some(item_id) == items_ref.arrow
            || Some(item_id) == items_ref.tipped_arrow
            || Some(item_id) == items_ref.spectral_arrow
            || Some(item_id) == items_ref.fire_charge
            || Some(item_id) == items_ref.wind_charge
            || Some(item_id) == items_ref.snowball
            || Some(item_id) == items_ref.egg
            || Some(item_id) == items_ref.blue_egg
            || Some(item_id) == items_ref.brown_egg
            || Some(item_id) == items_ref.splash_potion
            || Some(item_id) == items_ref.lingering_potion
            || Some(item_id) == items_ref.experience_bottle
            || Some(item_id) == items_ref.firework_rocket
        {
            self.shrink_container_slot(pos, slot, 1);
            let (scale, y_offset, power, uncertainty, level_event) =
                if Some(item_id) == items_ref.fire_charge {
                    (1.0_f64, 0.0_f64, 1.0_f32, 6.666_666_5_f32, 1018_u32)
                } else if Some(item_id) == items_ref.wind_charge {
                    (1.0_f64, 0.0_f64, 1.0_f32, 6.666_666_5_f32, 1051_u32)
                } else if Some(item_id) == items_ref.splash_potion
                    || Some(item_id) == items_ref.lingering_potion
                    || Some(item_id) == items_ref.experience_bottle
                {
                    (0.7_f64, 0.1_f64, 1.375_f32, 3.0_f32, 1002_u32)
                } else if Some(item_id) == items_ref.firework_rocket {
                    (0.500_01_f64, 0.0_f64, 0.5_f32, 1.0_f32, 1004_u32)
                } else {
                    (0.7_f64, 0.1_f64, 1.1_f32, 6.0_f32, 1002_u32)
                };
            let [dx, dy, dz] = facing.step();
            let spawn_pos = [
                f64::from(pos.x) + 0.5 + scale * f64::from(dx),
                f64::from(pos.y) + 0.5 + scale * f64::from(dy) + y_offset,
                f64::from(pos.z) + 0.5 + scale * f64::from(dz),
            ];
            let spread_scale = 0.007_499_999_832_361_937_f64 * f64::from(uncertainty);
            let jitter = |engine: &mut Self| -> f64 {
                let u1 = (engine.next_rand_u64() as f64) / (u64::MAX as f64);
                let u2 = (engine.next_rand_u64() as f64) / (u64::MAX as f64);
                (u1 - u2) * spread_scale
            };
            let vx = (f64::from(dx) + jitter(self)) * f64::from(power);
            let vy = (f64::from(dy) + jitter(self)) * f64::from(power);
            let vz = (f64::from(dz) + jitter(self)) * f64::from(power);
            let proj_id = self.next_entity_id;
            self.next_entity_id = self.next_entity_id.saturating_add(1);
            self.dispensed_projectiles.push(DispensedProjectile {
                origin,
                id: proj_id,
                item: item_id,
                pos: spawn_pos,
                velocity: [vx, vy, vz],
                direction: facing,
                power,
                uncertainty,
                level_event,
            });
            entities.emit_level_event(pos, level_event, 0);
            self.dispenser_actions
                .push(DispenserAction::ProjectileFired {
                    pos,
                    direction: facing,
                    item: item_id,
                });
            return Ok(());
        }

        // Default: drop 1 item in front.
        self.shrink_container_slot(pos, slot, 1);
        let eid = entities.spawn_item(
            [
                f64::from(target.x) + 0.5,
                f64::from(target.y) + 0.5,
                f64::from(target.z) + 0.5,
            ],
            item_id,
            1,
        )?;
        self.record_ejection(eid, origin);
        entities.emit_level_event(pos, 1000, 0);
        self.dispenser_actions.push(DispenserAction::ItemDropped {
            pos,
            item: item_id,
            count: 1,
        });
        Ok(())
    }

    fn shrink_container_slot(&mut self, pos: BlockPos, slot: usize, amount: u8) {
        if let Some(container) = self.containers.get_mut(&pos)
            && let Some(entry) = container.slots.get_mut(slot)
            && let Some((id, count)) = *entry
        {
            if count <= amount {
                *entry = None;
                self.moved_stacks.remove(&(pos, slot));
                self.protected.remove(&(pos, slot));
                self.automation.inputs.remove(&(pos, slot));
            } else {
                *entry = Some((id, count - amount));
            }
        }
    }

    fn replace_or_consume_slot(
        &mut self,
        pos: BlockPos,
        slot: usize,
        count: u8,
        replacement: VanillaItemId,
        entities: &mut dyn EntityWorldAccess,
        at: [f64; 3],
    ) {
        if count <= 1 {
            if let Some(container) = self.containers.get_mut(&pos)
                && let Some(entry) = container.slots.get_mut(slot)
            {
                *entry = Some((replacement, 1));
            }
        } else {
            self.shrink_container_slot(pos, slot, 1);
            if let Some(container) = self.containers.get_mut(&pos) {
                for s in &mut container.slots {
                    if s.is_none() {
                        *s = Some((replacement, 1));
                        return;
                    }
                }
            }
            let _ = entities.spawn_item(at, replacement, 1);
        }
    }

    fn try_grow_crop_with_bonemeal(
        &mut self,
        state: VanillaBlockState,
    ) -> Option<VanillaBlockState> {
        let age_str = get_property(state, "age")?;
        let age: u8 = age_str.parse().ok()?;
        let bid = state_to_block(state)?;
        let name = block_name(bid);
        let max_age: u8 = match name {
            "wheat" | "carrots" | "potatoes" | "pumpkin_stem" | "melon_stem" => 7,
            "beetroots" | "nether_wart" => {
                return if name == "beetroots" && age < 3 {
                    Some(set_u8_prop(state, "age", (age + 1).min(3)))
                } else {
                    None
                };
            }
            _ => return None,
        };
        if age >= max_age {
            return None;
        }
        let delta = (self.next_rand_usize(4) as u8) + 2;
        Some(set_u8_prop(state, "age", (age + delta).min(max_age)))
    }

    // -----------------------------------------------------------------------
    // Hoppers (8-tick transfer cooldown)
    // -----------------------------------------------------------------------

    fn tick_hoppers(
        &mut self,
        world: &dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let hopper_id = block_ids().hopper;
        let mut positions: Vec<BlockPos> = self
            .containers
            .keys()
            .copied()
            .filter(|&pos| world.get_block(pos).ok().and_then(state_to_block) == Some(hopper_id))
            .collect();
        positions.sort_unstable_by_key(|p| (p.y, p.z, p.x));
        let mut ticked_hoppers = HashSet::with_capacity(positions.len());

        for pos in positions {
            ticked_hoppers.insert(pos);
            let Ok(state) = world.get_block(pos) else {
                continue;
            };
            let cooldown = self.hopper_cooldowns.get(&pos).copied().unwrap_or(0);
            let next_cooldown = cooldown.saturating_sub(1);
            self.hopper_cooldowns.insert(pos, next_cooldown);
            if next_cooldown > 0 || !get_bool_prop(state, "enabled") {
                continue;
            }
            let Some(facing) = state_facing(state) else {
                continue;
            };

            let mut pushed = false;
            let mut pulled = false;

            // 1. Eject 1 item into facing container.
            let out_pos = facing.offset(pos);
            if self.containers.contains_key(&out_pos) {
                let out_was_empty = self
                    .containers
                    .get(&out_pos)
                    .is_some_and(ContainerState::is_empty);
                let out_is_hopper =
                    world.get_block(out_pos).ok().and_then(state_to_block) == Some(hopper_id);
                let slot_count = self.containers.get(&pos).map_or(0, |c| c.slots.len());
                for slot in 0..slot_count {
                    if let Some((item_id, _)) = self
                        .containers
                        .get(&pos)
                        .and_then(|c| c.slots.get(slot).copied().flatten())
                        && self.move_one(world, (pos, slot), out_pos, item_id, facing.opposite())
                    {
                        self.shrink_container_slot(pos, slot, 1);
                        if out_was_empty
                            && out_is_hopper
                            && self.hopper_cooldowns.get(&out_pos).copied().unwrap_or(0) == 0
                        {
                            let skip = u8::from(ticked_hoppers.contains(&out_pos));
                            self.hopper_cooldowns
                                .insert(out_pos, HOPPER_TRANSFER_COOLDOWN.saturating_sub(skip));
                        }
                        pushed = true;
                        break;
                    }
                }
            }

            // 2. Pull 1 item from container above or ground item above.
            let is_full = self
                .containers
                .get(&pos)
                .is_some_and(ContainerState::is_full);
            if !is_full {
                let above_pos = Direction::Up.offset(pos);
                if self.containers.contains_key(&above_pos) {
                    let (first, second) = automation::container_parts(world, above_pos);
                    'pull: for above_pos in std::iter::once(first).chain(second) {
                        let above_slots =
                            self.containers.get(&above_pos).map_or(0, |c| c.slots.len());
                        let allowed_slots = self.extractable_slots(world, above_pos, above_slots);
                        for slot in allowed_slots {
                            if let Some((item_id, _)) = self
                                .containers
                                .get(&above_pos)
                                .and_then(|c| c.slots.get(slot).copied().flatten())
                                && self.move_one(
                                    world,
                                    (above_pos, slot),
                                    pos,
                                    item_id,
                                    Direction::Up,
                                )
                            {
                                self.shrink_container_slot(above_pos, slot, 1);
                                pulled = true;
                                Self::enqueue_neighbors(queue, above_pos, None);
                                break 'pull;
                            }
                        }
                    }
                } else {
                    let above_state = world.get_block(above_pos).unwrap_or(VanillaBlockState::AIR);
                    let blocked = is_redstone_conductor(above_state);
                    if !blocked {
                        for idx in 0..self.ground_items.len() {
                            let gi = self.ground_items[idx];
                            if gi.pos != above_pos && gi.pos != pos {
                                continue;
                            }
                            let mut left = gi.count;
                            if gi.components {
                                if let Some(id) = gi.id
                                    && self.insert_distinct(
                                        world,
                                        pos,
                                        gi.item,
                                        gi.count,
                                        Direction::Up,
                                        StackOrigin::Ground(id),
                                    )
                                {
                                    left = 0;
                                }
                            } else {
                                while left > 0
                                    && self.try_insert_into_container(
                                        pos,
                                        gi.item,
                                        1,
                                        Direction::Up,
                                        world,
                                    )
                                {
                                    left -= 1;
                                }
                            }
                            if left == gi.count {
                                continue;
                            }
                            if let Some(id) = gi.id {
                                self.pickups.push((id, gi.count - left));
                            }
                            if left == 0 {
                                self.ground_items.remove(idx);
                            } else {
                                self.ground_items[idx].count = left;
                            }
                            pulled = true;
                            break;
                        }
                    }
                }
            }

            if pushed || pulled {
                self.hopper_cooldowns.insert(pos, HOPPER_TRANSFER_COOLDOWN);
                Self::enqueue_neighbors(queue, pos, None);
                self.events.push(RedstoneEvent::HopperTransferred {
                    pos,
                    pushed,
                    pulled,
                });
                let _ = entities;
            }
        }
        Ok(())
    }

    fn extractable_slots(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        slot_count: usize,
    ) -> Vec<usize> {
        let name = world
            .get_block(pos)
            .ok()
            .and_then(state_to_block)
            .map(block_name);
        let at = |i: usize| {
            self.containers
                .get(&pos)?
                .slots
                .get(i)?
                .and_then(|(item, _)| items::item_name(item))
        };
        match name {
            Some("furnace" | "blast_furnace" | "smoker") => {
                if matches!(at(1), Some("bucket" | "water_bucket")) {
                    vec![2, 1]
                } else {
                    vec![2]
                }
            }
            Some("brewing_stand") => {
                if at(3) == Some("glass_bottle") {
                    vec![0, 1, 2, 3]
                } else {
                    vec![0, 1, 2]
                }
            }
            _ => (0..slot_count).collect(),
        }
    }

    fn try_insert_into_container(
        &mut self,
        target: BlockPos,
        item: VanillaItemId,
        amount: u8,
        into_face: Direction,
        world: &dyn WorldAccess,
    ) -> bool {
        let target_bid = world
            .get_block(target)
            .ok()
            .and_then(state_to_block)
            .unwrap_or(BlockId::AIR);
        let (first, second) = automation::container_parts(world, target);
        for target in std::iter::once(first).chain(second) {
            let candidate_slots = self.insert_slots(target, target_bid, item, into_face);
            let Some(container) = self.containers.get_mut(&target) else {
                continue;
            };
            let max_stack = if block_name(target_bid) == "brewing_stand" {
                1
            } else {
                items::max_stack_size(item).max(1)
            };
            for slot in candidate_slots {
                let Some(entry) = container.slots.get_mut(slot) else {
                    continue;
                };
                match entry {
                    Some((other, n))
                        if *other == item && max_stack.saturating_sub(*n) >= amount =>
                    {
                        *n += amount;
                        return true;
                    }
                    None if amount <= max_stack => {
                        *entry = Some((item, amount));
                        return true;
                    }
                    _ => {}
                }
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // TNT Ignition & Countdown
    // -----------------------------------------------------------------------

    fn spawn_primed_tnt(&mut self, entities: &mut dyn EntityWorldAccess, pos: BlockPos, fuse: u16) {
        let id = self.next_entity_id;
        self.next_entity_id = self.next_entity_id.saturating_add(1);
        let world_pos = [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y),
            f64::from(pos.z) + 0.5,
        ];
        let rot = ((self.next_rand_u64() as f64) / (u64::MAX as f64)) * std::f64::consts::TAU;
        let velocity = [-rot.sin() * 0.02, 0.2, -rot.cos() * 0.02];
        self.primed_tnt.push(PrimedTntState {
            id,
            pos: world_pos,
            velocity,
            fuse,
        });
        entities.emit_sound(world_pos, 1, 1.0, 1.0);
        self.events.push(RedstoneEvent::TntPrimed { id, pos, fuse });
    }

    fn ignite_tnt_internal(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        short_fuse: bool,
        queue: &mut NeighborQueue,
    ) -> Result<bool, WorldError> {
        let Ok(state) = world.get_block(pos) else {
            return Ok(false);
        };
        if state_to_block(state) != Some(block_ids().tnt) {
            return Ok(false);
        }
        world.set_block(pos, VanillaBlockState::AIR)?;
        let fuse = if short_fuse {
            10 + (self.next_rand_usize(21) as u16)
        } else {
            TNT_FUSE_TICKS
        };
        self.spawn_primed_tnt(entities, pos, fuse);
        Self::enqueue_neighbors(queue, pos, None);
        Ok(true)
    }

    /// Ignites a TNT block at `pos` (redstone, fire, flint_and_steel, or chain explosion).
    pub fn ignite_tnt(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        short_fuse: bool,
    ) -> Result<bool, WorldError> {
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        let primed = self.ignite_tnt_internal(world, entities, pos, short_fuse, &mut queue)?;
        if primed {
            self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
            self.drain_block_events(world, entities, &mut stats)?;
        }
        Ok(primed)
    }

    fn resolve_tnt_axis(
        world: &dyn WorldAccess,
        pos: &mut [f64; 3],
        vel: &mut [f64; 3],
        axis: usize,
    ) -> bool {
        const HALF_W: f64 = 0.49;
        const HEIGHT: f64 = 0.98;
        const EPS: f64 = 1e-6;

        let orig_d = vel[axis];
        let mut d = orig_d;
        let min = [pos[0] - HALF_W, pos[1], pos[2] - HALF_W];
        let max = [pos[0] + HALF_W, pos[1] + HEIGHT, pos[2] + HALF_W];

        let mut b0 = [
            min[0].floor() as i32,
            min[1].floor() as i32,
            min[2].floor() as i32,
        ];
        let mut b1 = [
            max[0].floor() as i32,
            max[1].floor() as i32,
            max[2].floor() as i32,
        ];
        b0[axis] = (min[axis] + d.min(0.0)).floor() as i32;
        b1[axis] = (max[axis] + d.max(0.0)).floor() as i32;

        let o1 = (axis + 1) % 3;
        let o2 = (axis + 2) % 3;
        for bx in b0[0]..=b1[0] {
            for bz in b0[2]..=b1[2] {
                for by in b0[1]..=b1[1] {
                    let Ok(st) = world.get_block(BlockPos {
                        x: bx,
                        y: by,
                        z: bz,
                    }) else {
                        continue;
                    };
                    let base = [f64::from(bx), f64::from(by), f64::from(bz)];
                    for &shape_idx in blocks::collision_shapes(st) {
                        let Some(sb) = blocks::shape_box(shape_idx) else {
                            continue;
                        };
                        let bmin = [
                            base[0] + f64::from(sb.min[0]),
                            base[1] + f64::from(sb.min[1]),
                            base[2] + f64::from(sb.min[2]),
                        ];
                        let bmax = [
                            base[0] + f64::from(sb.max[0]),
                            base[1] + f64::from(sb.max[1]),
                            base[2] + f64::from(sb.max[2]),
                        ];
                        if max[o1] > bmin[o1] + EPS
                            && min[o1] < bmax[o1] - EPS
                            && max[o2] > bmin[o2] + EPS
                            && min[o2] < bmax[o2] - EPS
                        {
                            if d < 0.0 && bmax[axis] <= min[axis] + EPS {
                                d = d.max(bmax[axis] - min[axis]);
                            } else if d > 0.0 && bmin[axis] >= max[axis] - EPS {
                                d = d.min(bmin[axis] - max[axis]);
                            }
                        }
                    }
                }
            }
        }
        pos[axis] += d;
        let collided = (d - orig_d).abs() > 1e-9;
        if collided {
            vel[axis] = 0.0;
        }
        collided && orig_d < 0.0
    }

    fn move_tnt_with_collision(world: &dyn WorldAccess, tnt: &mut PrimedTntState) -> bool {
        let on_ground = Self::resolve_tnt_axis(world, &mut tnt.pos, &mut tnt.velocity, 1);
        let _ = Self::resolve_tnt_axis(world, &mut tnt.pos, &mut tnt.velocity, 0);
        let _ = Self::resolve_tnt_axis(world, &mut tnt.pos, &mut tnt.velocity, 2);
        on_ground
    }

    fn tick_primed_tnt(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
    ) -> Result<(), WorldError> {
        let mut remaining = Vec::with_capacity(self.primed_tnt.len());
        let mut exploded = Vec::new();
        for mut tnt in self.primed_tnt.drain(..) {
            tnt.velocity[1] -= 0.04;
            let on_ground = Self::move_tnt_with_collision(world, &mut tnt);
            tnt.velocity[0] *= 0.98;
            tnt.velocity[1] *= 0.98;
            tnt.velocity[2] *= 0.98;
            if on_ground {
                tnt.velocity[0] *= 0.7;
                tnt.velocity[1] *= -0.5;
                tnt.velocity[2] *= 0.7;
            }
            tnt.fuse = tnt.fuse.saturating_sub(1);
            if tnt.fuse == 0 {
                if exploded.len() < MAX_EXPLOSIONS_PER_TICK {
                    exploded.push(tnt);
                } else {
                    tnt.fuse = 1;
                    remaining.push(tnt);
                }
            } else {
                remaining.push(tnt);
            }
        }
        self.primed_tnt = remaining;

        for tnt in exploded {
            let center = [tnt.pos[0], tnt.pos[1] + 0.06125, tnt.pos[2]];
            entities.trigger_explosion(center, 4.0, false, true)?;
            self.events.push(RedstoneEvent::TntExploded {
                id: tnt.id,
                pos: center,
            });
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Rails, Daylight Detector, Tripwire, Target, NoteBlock, Bell, Lectern
    // -----------------------------------------------------------------------

    fn update_powered_rail_state(
        &self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let was_powered = get_bool_prop(state, "powered");
        let should_power = self.has_neighbor_signal(world, pos)
            || self.find_powered_rail_signal(world, pos, state, bid, true, 0)
            || self.find_powered_rail_signal(world, pos, state, bid, false, 0);

        if should_power != was_powered {
            world.set_block(pos, set_bool_prop(state, "powered", should_power))?;
            Self::enqueue_neighbors(queue, Direction::Down.offset(pos), None);
            if get_property(state, "shape").is_some_and(|s| s.starts_with("ascending_")) {
                Self::enqueue_neighbors(queue, Direction::Up.offset(pos), None);
            }
            Self::enqueue_neighbors(queue, pos, None);
        }
        Ok(())
    }

    fn find_powered_rail_signal(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        bid: BlockId,
        forward: bool,
        depth: u8,
    ) -> bool {
        if depth >= POWERED_RAIL_MAX_DISTANCE {
            return false;
        }
        let Some(shape) = get_property(state, "shape") else {
            return false;
        };
        let mut x = pos.x;
        let mut y = pos.y;
        let mut z = pos.z;
        let mut check_below = true;
        let expected_axis_shape = match shape {
            "north_south" => {
                if forward {
                    z += 1;
                } else {
                    z -= 1;
                }
                "north_south"
            }
            "east_west" => {
                if forward {
                    x -= 1;
                } else {
                    x += 1;
                }
                "east_west"
            }
            "ascending_east" => {
                if forward {
                    x -= 1;
                } else {
                    x += 1;
                    y += 1;
                    check_below = false;
                }
                "east_west"
            }
            "ascending_west" => {
                if forward {
                    x -= 1;
                    y += 1;
                    check_below = false;
                } else {
                    x += 1;
                }
                "east_west"
            }
            "ascending_north" => {
                if forward {
                    z += 1;
                } else {
                    z -= 1;
                    y += 1;
                    check_below = false;
                }
                "north_south"
            }
            "ascending_south" => {
                if forward {
                    z += 1;
                    y += 1;
                    check_below = false;
                } else {
                    z -= 1;
                }
                "north_south"
            }
            _ => return false,
        };

        let next_pos = BlockPos { x, y, z };
        if self.is_same_rail_with_power(world, next_pos, bid, forward, depth, expected_axis_shape) {
            return true;
        }
        check_below
            && self.is_same_rail_with_power(
                world,
                BlockPos { x, y: y - 1, z },
                bid,
                forward,
                depth,
                expected_axis_shape,
            )
    }

    fn is_same_rail_with_power(
        &self,
        world: &dyn WorldAccess,
        pos: BlockPos,
        bid: BlockId,
        forward: bool,
        depth: u8,
        dir_shape: &str,
    ) -> bool {
        let Ok(state) = world.get_block(pos) else {
            return false;
        };
        if state_to_block(state) != Some(bid) {
            return false;
        }
        let Some(my_shape) = get_property(state, "shape") else {
            return false;
        };
        if dir_shape == "east_west"
            && matches!(
                my_shape,
                "north_south" | "ascending_north" | "ascending_south"
            )
        {
            return false;
        }
        if dir_shape == "north_south"
            && matches!(my_shape, "east_west" | "ascending_east" | "ascending_west")
        {
            return false;
        }
        if !get_bool_prop(state, "powered") {
            return false;
        }
        if self.has_neighbor_signal(world, pos) {
            return true;
        }
        self.find_powered_rail_signal(world, pos, state, bid, forward, depth + 1)
    }

    fn tick_daylight_detectors(
        &mut self,
        world: &mut dyn WorldAccess,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let detector_id = block_ids().daylight_detector;
        let positions: Vec<BlockPos> = self.daylight_detectors.iter().copied().collect();
        for pos in positions {
            let Ok(state) = world.get_block(pos) else {
                continue;
            };
            if state_to_block(state) != Some(detector_id) {
                self.daylight_detectors.remove(&pos);
                continue;
            }
            self.update_daylight_detector(world, pos, state, queue)?;
        }
        Ok(())
    }

    fn update_daylight_detector(
        &self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let power = self.compute_daylight_signal(world, state);
        if power != get_u8_prop(state, "power") {
            world.set_block(pos, set_u8_prop(state, "power", power))?;
            Self::enqueue_neighbors(queue, pos, None);
        }
        Ok(())
    }

    fn compute_daylight_signal(&self, world: &dyn WorldAccess, state: VanillaBlockState) -> u8 {
        if !world.dimension().has_skylight() {
            return 0;
        }
        let sky_darkness = world.sky_darkness();
        let effective_sky = 15_u8.saturating_sub(sky_darkness);
        let inverted = get_bool_prop(state, "inverted");
        if inverted {
            return 15_u8.saturating_sub(effective_sky);
        }
        if effective_sky == 0 {
            return 0;
        }
        let day_ticks = (world.day_time() % 24_000) as f64;
        let sun_angle = ((day_ticks / 24_000.0) - 0.25).rem_euclid(1.0) * std::f64::consts::TAU;
        let offset = if sun_angle < std::f64::consts::PI {
            0.0
        } else {
            std::f64::consts::TAU
        };
        let adjusted = sun_angle + (offset - sun_angle) * 0.2;
        let raw = (f64::from(effective_sky) * adjusted.cos()).round() as i32;
        raw.clamp(0, 15) as u8
    }

    #[allow(clippy::too_many_arguments)]
    fn calculate_tripwire_state(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        is_being_destroyed: bool,
        can_update: bool,
        wire_source: i32,
        wire_source_state: Option<VanillaBlockState>,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let Some(direction) = state_facing(state) else {
            return Ok(());
        };
        let ids = block_ids();
        let mut attached = !is_being_destroyed;
        let mut powered = false;
        let mut receiver_dist = 0_i32;
        let mut wire_states: [Option<VanillaBlockState>; 42] = [None; 42];

        for i in 1..TRIPWIRE_MAX_DISTANCE {
            let test_pos = direction.offset_by(pos, i);
            let wire_state = world.get_block(test_pos).unwrap_or(VanillaBlockState::AIR);
            let wire_bid = state_to_block(wire_state);
            if wire_bid == Some(ids.tripwire_hook) {
                if state_facing(wire_state) == Some(direction.opposite()) {
                    receiver_dist = i;
                }
                break;
            }
            if wire_bid != Some(ids.tripwire) && i != wire_source {
                wire_states[i as usize] = None;
                attached = false;
            } else {
                let st = if i == wire_source {
                    wire_source_state.unwrap_or(wire_state)
                } else {
                    wire_state
                };
                let wire_armed = !get_bool_prop(st, "disarmed");
                let wire_powered = get_bool_prop(st, "powered");
                powered |= wire_armed && wire_powered;
                wire_states[i as usize] = Some(st);
                if i == wire_source {
                    self.schedule_tick(pos, ids.tripwire_hook, 10, RedstoneTickPriority::Normal);
                    attached &= wire_armed;
                }
            }
        }

        attached &= receiver_dist > 1;
        powered &= attached;

        let hook_base = default_state(ids.tripwire_hook).unwrap_or(state);
        let new_hook = set_bool_prop(
            set_bool_prop(hook_base, "attached", attached),
            "powered",
            powered,
        );

        if receiver_dist > 0 {
            let test_pos = direction.offset_by(pos, receiver_dist);
            let opposite = direction.opposite();
            let rx_state = with_property(new_hook, "facing", opposite.as_str()).unwrap_or(new_hook);
            world.set_block(test_pos, rx_state)?;
            Self::enqueue_neighbors(queue, test_pos, None);
            Self::enqueue_neighbors(queue, opposite.opposite().offset(test_pos), None);
        }

        if !is_being_destroyed {
            let self_state =
                with_property(new_hook, "facing", direction.as_str()).unwrap_or(new_hook);
            world.set_block(pos, self_state)?;
            if can_update {
                Self::enqueue_neighbors(queue, pos, None);
                Self::enqueue_neighbors(queue, direction.opposite().offset(pos), None);
            }
        }

        for i in 1..receiver_dist {
            if let Some(wdata) = wire_states[i as usize] {
                let test_pos = direction.offset_by(pos, i);
                if let Ok(cur) = world.get_block(test_pos)
                    && let Some(cur_bid) = state_to_block(cur)
                    && (cur_bid == ids.tripwire || cur_bid == ids.tripwire_hook)
                {
                    world.set_block(test_pos, set_bool_prop(wdata, "attached", attached))?;
                }
            }
        }

        Ok(())
    }

    fn tripwire_update_source(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let ids = block_ids();
        for dir in [Direction::South, Direction::West] {
            for i in 1..TRIPWIRE_MAX_DISTANCE {
                let test_pos = dir.offset_by(pos, i);
                let Ok(st) = world.get_block(test_pos) else {
                    break;
                };
                let bid = state_to_block(st);
                if bid == Some(ids.tripwire_hook) {
                    if state_facing(st) == Some(dir.opposite()) {
                        self.calculate_tripwire_state(
                            world,
                            test_pos,
                            st,
                            false,
                            true,
                            i,
                            Some(state),
                            queue,
                        )?;
                    }
                    break;
                } else if bid != Some(ids.tripwire) {
                    break;
                }
            }
        }
        Ok(())
    }

    fn update_note_block_instrument_and_power(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<(), WorldError> {
        let above_state = world
            .get_block(Direction::Up.offset(pos))
            .unwrap_or(VanillaBlockState::AIR);
        let below_state = world
            .get_block(Direction::Down.offset(pos))
            .unwrap_or(VanillaBlockState::AIR);

        let above_inst = state_info(above_state).map_or(Instrument::Harp, |i| i.instrument);
        let inst = if Self::instrument_works_above(above_inst) {
            above_inst
        } else {
            let below_inst = state_info(below_state).map_or(Instrument::Harp, |i| i.instrument);
            if Self::instrument_works_above(below_inst) {
                Instrument::Harp
            } else {
                below_inst
            }
        };

        let mut updated = with_property(state, "instrument", inst.as_str()).unwrap_or(state);
        let signal = self.has_neighbor_signal(world, pos);
        if signal != get_bool_prop(updated, "powered") {
            if signal {
                self.play_note_block(world, entities, pos, updated, inst);
            }
            updated = set_bool_prop(updated, "powered", signal);
        }
        if updated != state {
            world.set_block(pos, updated)?;
        }
        Ok(())
    }

    fn instrument_works_above(inst: Instrument) -> bool {
        matches!(
            inst,
            Instrument::Zombie
                | Instrument::Skeleton
                | Instrument::Creeper
                | Instrument::Dragon
                | Instrument::WitherSkeleton
                | Instrument::Piglin
                | Instrument::CustomHead
        )
    }

    fn play_note_block(
        &mut self,
        world: &dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        inst: Instrument,
    ) {
        let above_air = world
            .get_block(Direction::Up.offset(pos))
            .ok()
            .is_none_or(is_air);
        if !Self::instrument_works_above(inst) && !above_air {
            return;
        }
        let note = get_u8_prop(state, "note").min(24);
        let pitch = 2.0_f32.powf((f32::from(note) - 12.0) / 12.0);
        entities.emit_block_event(pos, 0, note);
        entities.emit_sound(
            [
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.5,
                f64::from(pos.z) + 0.5,
            ],
            2,
            3.0,
            pitch,
        );
        self.events.push(RedstoneEvent::NotePlayed {
            pos,
            instrument: inst,
            note,
            pitch,
        });
    }

    fn emit_bell_ring(
        &mut self,
        _world: &dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
    ) {
        let dir = state_facing(state).unwrap_or(Direction::North);
        entities.emit_block_event(pos, 1, dir.to_3d_data_value());
        entities.emit_sound(
            [
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.5,
                f64::from(pos.z) + 0.5,
            ],
            3,
            2.0,
            1.0,
        );
        self.events.push(RedstoneEvent::BellRung {
            pos,
            direction: dir,
        });
    }

    // -----------------------------------------------------------------------
    // Interactive Player/Entity Triggers
    // -----------------------------------------------------------------------

    /// Toggles a lever at `pos` and propagates neighbor updates. Returns new `powered` state.
    pub fn toggle_lever(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().lever) {
            return Ok(false);
        }
        let new_powered = !get_bool_prop(state, "powered");
        let updated = set_bool_prop(state, "powered", new_powered);
        world.set_block(pos, updated)?;
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        Self::enqueue_neighbors(&mut queue, pos, None);
        if let Some(conn) = face_attached_connected_dir(updated) {
            Self::enqueue_neighbors(&mut queue, conn.opposite().offset(pos), None);
        }
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(new_powered)
    }

    /// Presses a button at `pos` (stone: 20t, wooden: 30t). Returns `true` if pressed.
    pub fn press_button(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(false);
        };
        if !is_button_id(bid) || get_bool_prop(state, "powered") {
            return Ok(false);
        }
        let updated = set_bool_prop(state, "powered", true);
        world.set_block(pos, updated)?;
        self.schedule_tick(
            pos,
            bid,
            button_press_ticks(bid),
            RedstoneTickPriority::Normal,
        );

        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        Self::enqueue_neighbors(&mut queue, pos, None);
        if let Some(conn) = face_attached_connected_dir(updated) {
            Self::enqueue_neighbors(&mut queue, conn.opposite().offset(pos), None);
        }
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(true)
    }

    /// Cycles a repeater's `delay` property (`1 -> 2 -> 3 -> 4 -> 1`).
    pub fn cycle_repeater_delay(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
    ) -> Result<Option<u8>, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().repeater) {
            return Ok(None);
        }
        let cur = get_u8_prop(state, "delay").clamp(1, 4);
        let next = if cur >= 4 { 1 } else { cur + 1 };
        world.set_block(pos, set_u8_prop(state, "delay", next))?;
        Ok(Some(next))
    }

    /// Toggles a comparator's `mode` (`compare` <-> `subtract`) and refreshes its output.
    pub fn toggle_comparator_mode(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().comparator) {
            return Ok(false);
        }
        let next_mode = if get_property(state, "mode") == Some("subtract") {
            "compare"
        } else {
            "subtract"
        };
        let updated = with_property(state, "mode", next_mode).unwrap_or(state);
        world.set_block(pos, updated)?;
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        self.refresh_comparator_output(world, pos, updated, &mut queue)?;
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(true)
    }

    /// Toggles a cross/dot redstone wire shape (`useWithoutItem`).
    pub fn toggle_wire_shape(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().redstone_wire) {
            return Ok(false);
        }
        let is_cross = get_property(state, "north") != Some("none")
            && get_property(state, "south") != Some("none")
            && get_property(state, "east") != Some("none")
            && get_property(state, "west") != Some("none");
        let is_dot = Self::wire_is_dot(state);
        if !is_cross && !is_dot {
            return Ok(false);
        }
        let power = get_u8_prop(state, "power");
        let base = default_state(block_ids().redstone_wire).unwrap_or(state);
        let candidate = if is_cross {
            set_u8_prop(base, "power", power)
        } else {
            let mut cross = base;
            for d in Direction::HORIZONTAL {
                cross = with_property(cross, d.as_str(), "side").unwrap_or(cross);
            }
            set_u8_prop(cross, "power", power)
        };
        let next_state = self.compute_wire_connection_state(world, pos, candidate);
        if next_state == state {
            return Ok(false);
        }
        world.set_block(pos, next_state)?;
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        Self::enqueue_neighbors(&mut queue, pos, None);
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(true)
    }

    /// Toggles a daylight detector between normal and inverted mode.
    pub fn toggle_daylight_detector(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().daylight_detector) {
            return Ok(false);
        }
        let flipped = set_bool_prop(state, "inverted", !get_bool_prop(state, "inverted"));
        world.set_block(pos, flipped)?;
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        self.update_daylight_detector(world, pos, flipped, &mut queue)?;
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(true)
    }

    /// Refreshes a daylight detector at `pos` immediately for the current `world.day_time()`.
    pub fn update_daylight_detector_at(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<u8, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().daylight_detector) {
            return Ok(0);
        }
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        self.update_daylight_detector(world, pos, state, &mut queue)?;
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(get_u8_prop(world.get_block(pos)?, "power"))
    }

    /// Interacts with a door (wooden/copper doors toggle; `iron_door` rejects hand opening).
    pub fn interact_door(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(false);
        };
        if !is_door_id(bid) || bid == block_ids().iron_door {
            return Ok(false);
        }
        let next_open = !get_bool_prop(state, "open");
        world.set_block(pos, set_bool_prop(state, "open", next_open))?;
        let other_pos = if get_property(state, "half") == Some("lower") {
            Direction::Up.offset(pos)
        } else {
            Direction::Down.offset(pos)
        };
        if let Ok(other) = world.get_block(other_pos)
            && state_to_block(other) == Some(bid)
        {
            world.set_block(other_pos, set_bool_prop(other, "open", next_open))?;
        }
        Ok(true)
    }

    /// Interacts with a trapdoor (`iron_trapdoor` rejects hand opening).
    pub fn interact_trapdoor(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(false);
        };
        if !is_trapdoor_id(bid) || bid == block_ids().iron_trapdoor {
            return Ok(false);
        }
        let next_open = !get_bool_prop(state, "open");
        world.set_block(pos, set_bool_prop(state, "open", next_open))?;
        Ok(true)
    }

    /// Interacts with a fence gate.
    pub fn interact_fence_gate(
        &mut self,
        world: &mut dyn WorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(false);
        };
        if !is_fence_gate_id(bid) {
            return Ok(false);
        }
        let next_open = !get_bool_prop(state, "open");
        world.set_block(pos, set_bool_prop(state, "open", next_open))?;
        Ok(true)
    }

    /// Tunes and plays a note block (`note` cycles `0..=24`). Returns the new note value.
    pub fn interact_note_block(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<Option<u8>, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().note_block) {
            return Ok(None);
        }
        let next_note = (get_u8_prop(state, "note") + 1) % 25;
        let updated = set_u8_prop(state, "note", next_note);
        world.set_block(pos, updated)?;
        let inst = state_info(updated).map_or(Instrument::Harp, |i| i.instrument);
        self.play_note_block(world, entities, pos, updated, inst);
        Ok(Some(next_note))
    }

    /// Rings a bell at `pos`.
    pub fn ring_bell(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        if state_to_block(state) != Some(block_ids().bell) {
            return Ok(false);
        }
        self.emit_bell_ring(world, entities, pos, state);
        Ok(true)
    }

    /// Emits a 2-tick lectern pulse on page turn (`powered = true`).
    pub fn pulse_lectern_page_turn(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let lectern_id = block_ids().lectern;
        if state_to_block(state) != Some(lectern_id) {
            return Ok(false);
        }
        world.set_block(pos, set_bool_prop(state, "powered", true))?;
        self.schedule_tick(pos, lectern_id, 2, RedstoneTickPriority::Normal);
        entities.emit_level_event(pos, 1043, 0);
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        Self::enqueue_neighbors(&mut queue, Direction::Down.offset(pos), None);
        self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
        self.drain_block_events(world, entities, &mut stats)?;
        Ok(true)
    }

    /// Updates a pressure plate at `pos` for `entity_count` overlapping entities.
    pub fn update_pressure_plate(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        entity_count: usize,
    ) -> Result<u8, WorldError> {
        let state = world.get_block(pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(0);
        };
        if !is_pressure_plate_id(bid) {
            return Ok(0);
        }
        let ids = block_ids();
        let signal: u8 = if bid == ids.light_weighted_pressure_plate {
            if entity_count == 0 {
                0
            } else {
                let c = entity_count.min(15) as f32;
                ((c / 15.0) * 15.0).ceil() as u8
            }
        } else if bid == ids.heavy_weighted_pressure_plate {
            if entity_count == 0 {
                0
            } else {
                let c = entity_count.min(150) as f32;
                ((c / 150.0) * 15.0).ceil() as u8
            }
        } else if entity_count > 0 {
            15
        } else {
            0
        };

        let old_signal = self.pressure_plate_signal(state, bid);
        if signal != old_signal {
            let next_state = if bid == ids.light_weighted_pressure_plate
                || bid == ids.heavy_weighted_pressure_plate
            {
                set_u8_prop(state, "power", signal)
            } else {
                set_bool_prop(state, "powered", signal > 0)
            };
            world.set_block(pos, next_state)?;
            let mut stats = RedstoneStepStats::default();
            let mut queue = NeighborQueue::new();
            Self::enqueue_neighbors(&mut queue, pos, None);
            Self::enqueue_neighbors(&mut queue, Direction::Down.offset(pos), None);
            self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
            self.drain_block_events(world, entities, &mut stats)?;
        }
        if signal > 0 {
            self.schedule_tick(
                pos,
                bid,
                pressure_plate_ticks(bid),
                RedstoneTickPriority::Normal,
            );
        }
        Ok(signal)
    }

    /// Updates a detector rail at `pos` when a minecart enters/leaves.
    pub fn update_detector_rail(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        minecart_present: bool,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let rail_id = block_ids().detector_rail;
        if state_to_block(state) != Some(rail_id) {
            return Ok(false);
        }
        let was_powered = get_bool_prop(state, "powered");
        if minecart_present != was_powered {
            world.set_block(pos, set_bool_prop(state, "powered", minecart_present))?;
            let mut stats = RedstoneStepStats::default();
            let mut queue = NeighborQueue::new();
            Self::enqueue_neighbors(&mut queue, pos, None);
            Self::enqueue_neighbors(&mut queue, Direction::Down.offset(pos), None);
            self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
            self.drain_block_events(world, entities, &mut stats)?;
        }
        if minecart_present {
            self.schedule_tick(pos, rail_id, 20, RedstoneTickPriority::Normal);
        }
        Ok(minecart_present)
    }

    /// Updates a tripwire block at `pos` when an entity enters/exits its hitbox.
    pub fn update_tripwire_entities(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        pos: BlockPos,
        entity_present: bool,
    ) -> Result<bool, WorldError> {
        let state = world.get_block(pos)?;
        let trip_id = block_ids().tripwire;
        if state_to_block(state) != Some(trip_id) {
            return Ok(false);
        }
        let was_powered = get_bool_prop(state, "powered");
        let mut stats = RedstoneStepStats::default();
        let mut queue = NeighborQueue::new();
        if entity_present != was_powered {
            let next_state = set_bool_prop(state, "powered", entity_present);
            world.set_block(pos, next_state)?;
            self.tripwire_update_source(world, pos, next_state, &mut queue)?;
            self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
            self.drain_block_events(world, entities, &mut stats)?;
        }
        if entity_present {
            self.schedule_tick(pos, trip_id, 10, RedstoneTickPriority::Normal);
        } else if was_powered {
            self.schedule_tick(pos, trip_id, 1, RedstoneTickPriority::Normal);
        }
        Ok(entity_present)
    }

    /// Handles a projectile hitting a block (`target` output power `1..=15` or flaming arrow on `tnt`).
    pub fn hit_target(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        hit: ProjectileHit,
    ) -> Result<u8, WorldError> {
        let state = world.get_block(hit.hit_pos)?;
        let Some(bid) = state_to_block(state) else {
            return Ok(0);
        };
        let ids = block_ids();

        if bid == ids.tnt && hit.is_on_fire {
            self.ignite_tnt(world, entities, hit.hit_pos, false)?;
            return Ok(0);
        }
        if bid != ids.target {
            return Ok(0);
        }

        let frac = |v: f64| -> f64 { (v - v.floor()).abs() };
        let dx = (frac(hit.hit_location[0]) - 0.5).abs();
        let dy = (frac(hit.hit_location[1]) - 0.5).abs();
        let dz = (frac(hit.hit_location[2]) - 0.5).abs();
        let dist = match hit.hit_face {
            Direction::Down | Direction::Up => dx.max(dz),
            Direction::North | Direction::South => dx.max(dy),
            Direction::West | Direction::East => dy.max(dz),
        };
        let normalized = ((0.5 - dist) / 0.5).clamp(0.0, 1.0);
        let strength = (15.0 * normalized).ceil().clamp(1.0, 15.0) as u8;
        let duration = if hit.is_arrow { 20 } else { 8 };

        if !self.has_scheduled_tick(hit.hit_pos, bid) {
            world.set_block(hit.hit_pos, set_u8_prop(state, "power", strength))?;
            self.schedule_tick(hit.hit_pos, bid, duration, RedstoneTickPriority::Normal);
            let mut stats = RedstoneStepStats::default();
            let mut queue = NeighborQueue::new();
            Self::enqueue_neighbors(&mut queue, hit.hit_pos, None);
            self.drain_neighbor_updates(world, entities, &mut queue, &mut stats)?;
            self.drain_block_events(world, entities, &mut stats)?;
        }
        Ok(strength)
    }
}

#[inline]
fn container_slot_count(bid: BlockId) -> usize {
    let ids = block_ids();
    if bid == ids.decorated_pot {
        1
    } else if bid == ids.furnace || bid == ids.blast_furnace || bid == ids.smoker {
        3
    } else if bid == ids.hopper {
        5
    } else if bid == ids.dispenser || bid == ids.dropper || bid == ids.crafter {
        9
    } else {
        27
    }
}

const MAX_NBT_DEPTH: usize = 32;

struct NbtReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> NbtReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u16(&mut self) -> Option<u16> {
        let end = self.pos.checked_add(2)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(u16::from_be_bytes([slice[0], slice[1]]))
    }

    fn read_i16(&mut self) -> Option<i16> {
        let end = self.pos.checked_add(2)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(i16::from_be_bytes([slice[0], slice[1]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let end = self.pos.checked_add(4)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    fn read_i64(&mut self) -> Option<i64> {
        let end = self.pos.checked_add(8)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(i64::from_be_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ]))
    }

    fn skip_bytes(&mut self, len: usize) -> Option<()> {
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        self.pos = end;
        Some(())
    }

    fn read_str(&mut self) -> Option<&'a str> {
        let len = usize::from(self.read_u16()?);
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        std::str::from_utf8(bytes).ok()
    }
}

fn read_nbt_int(reader: &mut NbtReader<'_>, tag_id: u8) -> Option<i64> {
    match tag_id {
        1 => reader.read_u8().map(|b| i64::from(b as i8)),
        2 => reader.read_i16().map(i64::from),
        3 => reader.read_i32().map(i64::from),
        4 => reader.read_i64(),
        _ => None,
    }
}

fn skip_nbt_payload(reader: &mut NbtReader<'_>, tag_id: u8, depth: usize) -> Option<()> {
    if depth > MAX_NBT_DEPTH {
        return None;
    }
    match tag_id {
        0 => Some(()),
        1 => reader.skip_bytes(1),
        2 => reader.skip_bytes(2),
        3 | 5 => reader.skip_bytes(4),
        4 | 6 => reader.skip_bytes(8),
        7 => {
            let len = usize::try_from(reader.read_i32()?).ok()?;
            reader.skip_bytes(len)
        }
        8 => {
            let len = usize::from(reader.read_u16()?);
            reader.skip_bytes(len)
        }
        9 => {
            let elem_tag = reader.read_u8()?;
            let count = usize::try_from(reader.read_i32()?).ok()?;
            if elem_tag == 0 {
                return (count == 0).then_some(());
            }
            if count > reader.remaining() {
                return None;
            }
            for _ in 0..count {
                skip_nbt_payload(reader, elem_tag, depth + 1)?;
            }
            Some(())
        }
        10 => loop {
            let child_tag = reader.read_u8()?;
            if child_tag == 0 {
                break Some(());
            }
            let _ = reader.read_str()?;
            skip_nbt_payload(reader, child_tag, depth + 1)?;
        },
        11 => {
            let count = usize::try_from(reader.read_i32()?).ok()?;
            reader.skip_bytes(count.checked_mul(4)?)
        }
        12 => {
            let count = usize::try_from(reader.read_i32()?).ok()?;
            reader.skip_bytes(count.checked_mul(8)?)
        }
        _ => None,
    }
}

fn read_nbt_item_stack<'a>(
    reader: &mut NbtReader<'a>,
    depth: usize,
) -> Option<(Option<&'a str>, Option<i64>)> {
    if depth > MAX_NBT_DEPTH {
        return None;
    }
    let mut id_name: Option<&'a str> = None;
    let mut count: Option<i64> = None;
    loop {
        let child_tag = reader.read_u8()?;
        if child_tag == 0 {
            break;
        }
        let name = reader.read_str()?;
        if name == "id" && child_tag == 8 {
            id_name = Some(reader.read_str()?);
        } else if (name == "count" || name == "Count") && (1..=4).contains(&child_tag) {
            count = read_nbt_int(reader, child_tag);
        } else {
            skip_nbt_payload(reader, child_tag, depth + 1)?;
        }
    }
    Some((id_name, count))
}

fn accumulate_nbt_item_stack(
    id_opt: Option<&str>,
    count_opt: Option<i64>,
    fullness: &mut f32,
    non_empty: &mut usize,
) {
    if matches!(id_opt, Some("air" | "minecraft:air")) {
        return;
    }
    if id_opt.is_none() && count_opt.is_none() {
        return;
    }
    let count = count_opt.unwrap_or(1);
    if count <= 0 {
        return;
    }
    let max_stack = id_opt
        .and_then(items::item_from_name)
        .map_or(64_u8, |id| items::max_stack_size(id).max(1));
    let max_stack_f = f32::from(max_stack);
    let count_clamped = (count.min(i64::from(u8::MAX)) as f32).min(max_stack_f);
    *fullness += count_clamped / max_stack_f;
    *non_empty += 1;
}

#[inline]
fn queue_ref(q: &mut NeighborQueue) -> &mut NeighborQueue {
    q
}

/// Checks whether a block at `pos` is a rail (helper exposed for rail-aware tests/callers).
#[inline]
pub fn is_rail(state: VanillaBlockState) -> bool {
    state_to_block(state).is_some_and(is_rail_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::BlockEntityRecord;
    use ironleaf_model::DimensionId;

    struct MemWorld {
        dimension: DimensionId,
        blocks: HashMap<BlockPos, VanillaBlockState>,
        block_entities: HashMap<BlockPos, BlockEntityRecord>,
        day_time: u64,
        sky_darkness: u8,
    }

    impl MemWorld {
        fn new() -> Self {
            Self {
                dimension: DimensionId::Overworld,
                blocks: HashMap::new(),
                block_entities: HashMap::new(),
                day_time: 6000,
                sky_darkness: 0,
            }
        }
    }

    impl WorldAccess for MemWorld {
        fn dimension(&self) -> DimensionId {
            self.dimension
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
            let prev = self
                .blocks
                .get(&pos)
                .copied()
                .unwrap_or(VanillaBlockState::AIR);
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

        fn day_time(&self) -> u64 {
            self.day_time
        }

        fn sky_darkness(&self) -> u8 {
            self.sky_darkness
        }
    }

    #[derive(Default)]
    struct MockEntities {
        spawned: Vec<String>,
        dropped_items: Vec<(VanillaItemId, u8, [f64; 3])>,
        explosions: Vec<([f64; 3], f32, bool, bool)>,
        block_events: Vec<(BlockPos, u8, u8)>,
        level_events: Vec<(BlockPos, u32, i32)>,
        sounds: Vec<([f64; 3], u16, f32, f32)>,
    }

    impl EntityWorldAccess for MockEntities {
        fn spawn_dispensed_entity(&mut self, _: [f64; 3], name: &str) -> bool {
            self.spawned.push(name.to_owned());
            true
        }
        fn spawn_item(
            &mut self,
            pos: [f64; 3],
            item: VanillaItemId,
            count: u8,
        ) -> Result<u64, WorldError> {
            self.dropped_items.push((item, count, pos));
            Ok(self.dropped_items.len() as u64)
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

        fn emit_block_event(&mut self, pos: BlockPos, event_id: u8, param: u8) {
            self.block_events.push((pos, event_id, param));
        }

        fn emit_sound(&mut self, pos: [f64; 3], sound_id: u16, volume: f32, pitch: f32) {
            self.sounds.push((pos, sound_id, volume, pitch));
        }

        fn emit_level_event(&mut self, pos: BlockPos, event_id: u32, data: i32) {
            self.level_events.push((pos, event_id, data));
        }
    }

    fn opt<T>(v: Option<T>, msg: &str) -> Result<T, String> {
        v.ok_or_else(|| msg.to_string())
    }

    fn werr<T>(r: Result<T, WorldError>) -> Result<T, String> {
        r.map_err(|e| format!("world error: {e:?}"))
    }

    fn block_state(name: &str) -> Result<VanillaBlockState, String> {
        opt(
            blocks::default_state_by_name(name),
            &format!("missing block {name}"),
        )
    }

    fn set_and_place(
        world: &mut MemWorld,
        engine: &mut RedstoneEngine,
        entities: &mut MockEntities,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<(), String> {
        let old = werr(world.set_block(pos, state))?;
        werr(engine.on_block_placed(world, entities, pos, old))?;
        Ok(())
    }

    fn p(x: i32, y: i32, z: i32) -> BlockPos {
        BlockPos { x, y, z }
    }

    #[test]
    fn wire_attenuation_and_step_up_glass_diode() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let glass = block_state("glass")?;
        let wire = block_state("redstone_wire")?;
        let rb = block_state("redstone_block")?;

        // Floor of stone at y=63 from x=0..=5, z=0
        for x in 0..=5 {
            werr(world.set_block(p(x, 63, 0), stone))?;
        }
        // Redstone block at (0, 64, 0), wire along x=1..=4
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), rb)?;
        for x in 1..=4 {
            set_and_place(&mut world, &mut engine, &mut entities, p(x, 64, 0), wire)?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "power"),
            Some("15")
        );
        assert_eq!(
            get_property(werr(world.get_block(p(2, 64, 0)))?, "power"),
            Some("14")
        );
        assert_eq!(
            get_property(werr(world.get_block(p(3, 64, 0)))?, "power"),
            Some("13")
        );
        assert_eq!(
            get_property(werr(world.get_block(p(4, 64, 0)))?, "power"),
            Some("12")
        );

        // Step up onto glass at (5, 64, 0) with wire at (5, 65, 0) -> glass is non-conductor:
        // wire at (4, 64, 0) connects UP ("side" since glass isn't sturdy on side? Wait: glass side_flags=0xff, so "up"!)
        // Signal travels UP onto glass (`12 -> 11`), but downward from glass at (6, 64, 0) is blocked?
        // Wait: in MC, transparent block allows wire UP, and blocks wire DOWN (`!neighborState.isRedstoneConductor`? Wait: on glass, wire at (5,65,0) does NOT go down if (5,64,0) is opaque; for glass, (5,64,0) is NOT conductor so from (6,64,0) looking at (5,64,0) -> (5,65,0) has canConnectUp=true, glass side_flags=0xff -> "up"!).
        // Let's verify stone above wire at (4, 65, 0) blocks step-up!
        set_and_place(&mut world, &mut engine, &mut entities, p(5, 64, 0), glass)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(5, 65, 0), wire)?;
        assert_eq!(
            get_property(werr(world.get_block(p(5, 65, 0)))?, "power"),
            Some("11")
        );
        assert_eq!(
            get_property(werr(world.get_block(p(4, 64, 0)))?, "east"),
            Some("up")
        );

        // Place stone at (4, 65, 0) -> cuts off step-up wire connection!
        set_and_place(&mut world, &mut engine, &mut entities, p(4, 65, 0), stone)?;
        assert_eq!(
            get_property(werr(world.get_block(p(5, 65, 0)))?, "power"),
            Some("0")
        );
        Ok(())
    }

    #[test]
    fn experimental_notifications_follow_connections_and_conductors() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut q = NeighborQueue::new();
        let pos = p(0, 64, 0);
        let wire = with_property(block_state("redstone_wire")?, "east", "side").ok_or("east")?;
        let east = Direction::East.offset(pos);
        let below = Direction::Down.offset(pos);
        werr(world.set_block(below, block_state("stone")?))?;
        RedstoneEngine::notify_wire_outputs(&world, &mut q, pos, wire, &HashSet::from([pos]));
        assert_eq!(q.pop_front(), Some((east, Some(Direction::West))));
        assert_eq!(q.pop_front(), Some((below, Some(Direction::Up))));
        assert_eq!(q.queue.len(), 5);
        assert!(q.queue.iter().all(|(p, _)| p.y < pos.y));
        Ok(())
    }

    #[test]
    fn wire_16_block_line_on_and_off() -> Result<(), String> {
        for experimental in [false, true] {
            check_wire_line(experimental)?;
        }
        Ok(())
    }
    fn check_wire_line(experimental: bool) -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        engine.set_experimental_wire(experimental);
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let wire = block_state("redstone_wire")?;
        let lever = block_state("lever")?;

        for x in 0..=16 {
            werr(world.set_block(p(x, 63, 0), stone))?;
        }
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), lever)?;
        for x in 1..=16 {
            set_and_place(&mut world, &mut engine, &mut entities, p(x, 64, 0), wire)?;
        }

        let on = werr(engine.toggle_lever(&mut world, &mut entities, p(0, 64, 0)))?;
        assert!(on);
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "power"),
            Some("15")
        );
        assert_eq!(
            get_property(werr(world.get_block(p(15, 64, 0)))?, "power"),
            Some("1")
        );
        assert_eq!(
            get_property(werr(world.get_block(p(16, 64, 0)))?, "power"),
            Some("0")
        );

        let off = werr(engine.toggle_lever(&mut world, &mut entities, p(0, 64, 0)))?;
        assert!(!off);
        for x in 1..=16 {
            assert_eq!(
                get_property(werr(world.get_block(p(x, 64, 0)))?, "power"),
                Some("0")
            );
        }
        Ok(())
    }

    #[test]
    fn torch_inversion_and_burnout() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let torch = block_state("redstone_torch")?;
        let wire = block_state("redstone_wire")?;

        // Floor torch inversion check + wall torch burnout clock
        werr(world.set_block(p(5, 63, 0), stone))?;
        set_and_place(&mut world, &mut engine, &mut entities, p(5, 64, 0), torch)?;
        assert_eq!(
            get_property(werr(world.get_block(p(5, 64, 0)))?, "lit"),
            Some("true")
        );

        // Self-feedback burnout clock:
        // wall torch at (1,64,0) on (0,64,0) stone -> powers (1,65,0) stone -> powers (0,65,0) wire -> powers (0,64,0) stone!
        let wall_torch = opt(
            with_property(block_state("redstone_wall_torch")?, "facing", "east"),
            "wall torch facing",
        )?;
        werr(world.set_block(p(0, 64, 0), stone))?;
        werr(world.set_block(p(1, 63, 0), stone))?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(1, 64, 0),
            wall_torch,
        )?;
        // Stone above wall torch at (1, 65, 0), wire on (0, 65, 0)
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 65, 0), stone)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 65, 0), wire)?;
        // Wire at (0,65,0) powers stone (0,64,0) -> turns off wall torch -> turns off wire -> turns on wall torch...
        for _ in 0..80 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert!(
            engine
                .events()
                .iter()
                .any(|e| matches!(e, RedstoneEvent::TorchBurnout { pos } if *pos == p(1, 64, 0))),
            "expected torch burnout event"
        );
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("false")
        );

        // Wait 165 ticks without input -> torch relights
        werr(world.set_block(p(0, 65, 0), VanillaBlockState::AIR))?;
        werr(engine.notify_neighbors_at(&mut world, &mut entities, p(0, 65, 0)))?;
        for _ in 0..165 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("true")
        );
        Ok(())
    }

    #[test]
    fn repeater_delay_and_side_locking() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let lever = opt(
            with_property(block_state("lever")?, "face", "floor"),
            "lever floor",
        )?;
        // Repeater at (1, 64, 0) facing west (reads from west=(0,64,0), outputs east=(2,64,0))
        let rep = opt(
            with_property(
                opt(
                    with_property(block_state("repeater")?, "facing", "west"),
                    "rep facing",
                )?,
                "delay",
                "2",
            ),
            "rep delay",
        )?;
        // Side-locking repeater at (1, 64, 1) facing south (outputs north into (1,64,0))
        let lock_rep = opt(
            with_property(block_state("repeater")?, "facing", "south"),
            "lock rep facing",
        )?;

        for x in 0..=2 {
            werr(world.set_block(p(x, 63, 0), stone))?;
        }
        werr(world.set_block(p(1, 63, 1), stone))?;
        werr(world.set_block(p(1, 63, 2), stone))?;

        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), lever)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 0), rep)?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(1, 64, 1),
            lock_rep,
        )?;
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 2), lever)?;

        // Turn main lever ON -> delay=2 means 4 ticks to turn on
        engine
            .toggle_lever(&mut world, &mut entities, p(0, 64, 0))
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..3 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "powered"),
            Some("false")
        );
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "powered"),
            Some("true")
        );

        // Lock the repeater by powering lock_rep (2 ticks)
        werr(engine.toggle_lever(&mut world, &mut entities, p(1, 64, 2)))?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "locked"),
            Some("true")
        );

        // Turn OFF main lever while locked -> repeater stays powered!
        werr(engine.toggle_lever(&mut world, &mut entities, p(0, 64, 0)))?;
        for _ in 0..10 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "powered"),
            Some("true")
        );

        // Unlock -> turns off after 4 ticks
        werr(engine.toggle_lever(&mut world, &mut entities, p(1, 64, 2)))?;
        for _ in 0..8 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "locked"),
            Some("false")
        );
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "powered"),
            Some("false")
        );
        Ok(())
    }

    #[test]
    fn comparator_compare_subtract_and_container_signal() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let barrel = block_state("barrel")?;
        let comp = opt(
            with_property(block_state("comparator")?, "facing", "west"),
            "comp facing",
        )?;
        let wire = block_state("redstone_wire")?;
        let rb = block_state("redstone_block")?;

        for x in 0..=4 {
            werr(world.set_block(p(x, 63, 0), stone))?;
        }
        werr(world.set_block(p(1, 63, 1), stone))?;
        werr(world.set_block(p(1, 63, 2), stone))?;
        werr(world.set_block(p(1, 63, 3), stone))?;

        // Barrel at (0, 64, 0) with 27 slots: fill 27 stacks -> signal 15, half-full -> signal 8
        let mut c = ContainerState::with_size(27);
        let stone_item = opt(items::item_from_name("stone"), "stone item")?;
        c.slots.fill(Some((stone_item, 64)));
        engine.set_container(p(0, 64, 0), c);
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), barrel)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 0), comp)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(2, 64, 0), wire)?;

        for _ in 0..3 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(engine.get_comparator_signal(p(1, 64, 0)), 15);
        assert_eq!(
            get_property(werr(world.get_block(p(2, 64, 0)))?, "power"),
            Some("15")
        );

        // Side wire at (1, 64, 1) powered by redstone_block at (1, 64, 3) via (1, 64, 2) -> side = 14
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 3), rb)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 2), wire)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 1), wire)?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 1)))?, "power"),
            Some("14")
        );

        // Compare mode: 15 >= 14 -> outputs 15
        for _ in 0..3 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(engine.get_comparator_signal(p(1, 64, 0)), 15);

        // Toggle to subtract mode -> 15 - 14 = 1!
        werr(engine.toggle_comparator_mode(&mut world, &mut entities, p(1, 64, 0)))?;
        assert_eq!(engine.get_comparator_signal(p(1, 64, 0)), 1);
        assert_eq!(
            get_property(werr(world.get_block(p(2, 64, 0)))?, "power"),
            Some("1")
        );
        Ok(())
    }

    #[test]
    fn piston_push_limit_slime_sticky_pull_and_quasi_connectivity() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let slime = block_state("slime_block")?;
        let rb = block_state("redstone_block")?;
        let sticky = opt(
            with_property(block_state("sticky_piston")?, "facing", "east"),
            "sticky east",
        )?;

        // 1. Exact 12-block push limit check
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), sticky)?;
        for x in 1..=12 {
            werr(world.set_block(p(x, 64, 0), stone))?;
        }
        assert!(
            PistonStructureResolver::resolve(&world, p(0, 64, 0), Direction::East, true).is_some()
        );
        werr(world.set_block(p(13, 64, 0), stone))?;
        assert!(
            PistonStructureResolver::resolve(&world, p(0, 64, 0), Direction::East, true).is_none()
        );

        // Clear line and test slime branching + sticky pull + quasi-connectivity at y+2!
        for x in 1..=13 {
            werr(world.set_block(p(x, 64, 0), VanillaBlockState::AIR))?;
        }
        werr(world.set_block(p(1, 64, 0), slime))?;
        werr(world.set_block(p(1, 65, 0), stone))?; // Attached vertically to slime!

        // Power piston via quasi-connectivity (redstone block at y+2 = (0, 66, 0)) + BUD neighbor update at (0, 65, 0)
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 66, 0), rb)?;
        assert_eq!(
            get_property(werr(world.get_block(p(0, 64, 0)))?, "extended"),
            Some("false")
        );
        werr(engine.notify_neighbors_at(&mut world, &mut entities, p(0, 65, 0)))?;
        // 2 ticks for moving pistons to settle
        werr(engine.tick(&mut world, &mut entities))?;
        werr(engine.tick(&mut world, &mut entities))?;

        assert_eq!(
            state_to_block(werr(world.get_block(p(1, 64, 0)))?),
            Some(block_ids().piston_head)
        );
        assert_eq!(
            state_to_block(werr(world.get_block(p(2, 64, 0)))?),
            Some(block_ids().slime_block)
        );
        assert_eq!(werr(world.get_block(p(2, 65, 0)))?, stone);

        // Remove quasi-connectivity power + update piston -> pulls slime + attached stone back!
        let old_rb = werr(world.set_block(p(0, 66, 0), VanillaBlockState::AIR))?;
        werr(engine.on_block_removed(&mut world, &mut entities, p(0, 66, 0), old_rb))?;
        werr(engine.notify_neighbors_at(&mut world, &mut entities, p(0, 65, 0)))?;
        werr(engine.tick(&mut world, &mut entities))?;
        werr(engine.tick(&mut world, &mut entities))?;

        assert_eq!(
            state_to_block(werr(world.get_block(p(1, 64, 0)))?),
            Some(block_ids().slime_block)
        );
        assert_eq!(werr(world.get_block(p(1, 65, 0)))?, stone);
        Ok(())
    }

    #[test]
    fn observer_pulse_hopper_transfer_and_tnt_explosion() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        // Observer at (1, 64, 0) facing west (detects (0,64,0), outputs to (2,64,0))
        let obs = opt(
            with_property(block_state("observer")?, "facing", "west"),
            "obs west",
        )?;
        let tnt = block_state("tnt")?;
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 0), obs)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(2, 64, 0), tnt)?;

        // Place stone in front of observer -> 2-tick pulse -> ignites TNT -> 80-tick fuse -> explosion!
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), stone)?;
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "powered"),
            Some("false")
        );
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "powered"),
            Some("true")
        );
        assert_eq!(engine.primed_tnt().len(), 1);
        assert_eq!(werr(world.get_block(p(2, 64, 0)))?, VanillaBlockState::AIR);

        // Two more ticks -> observer turns back off
        werr(engine.tick(&mut world, &mut entities))?;
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "powered"),
            Some("false")
        );

        // Finish remaining 78 ticks of 80-tick TNT fuse -> explosion triggers!
        for _ in 0..78 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert!(engine.primed_tnt().is_empty());
        assert_eq!(entities.explosions.len(), 1);

        // Hopper 8-tick transfer test: chest -> hopper -> chest
        let chest = block_state("chest")?;
        let hopper = block_state("hopper")?; // facing=down, enabled=true
        let diamond = opt(items::item_from_name("diamond"), "diamond item")?;

        let mut src_chest = ContainerState::with_size(27);
        src_chest.slots[0] = Some((diamond, 3));
        engine.set_container(p(10, 66, 10), src_chest);
        engine.set_container(p(10, 65, 10), ContainerState::with_size(5));
        engine.set_container(p(10, 64, 10), ContainerState::with_size(27));

        set_and_place(&mut world, &mut engine, &mut entities, p(10, 66, 10), chest)?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(10, 65, 10),
            hopper,
        )?;
        set_and_place(&mut world, &mut engine, &mut entities, p(10, 64, 10), chest)?;

        // Tick 1: pulls 1 from top chest and sets cooldown = 8
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            engine.get_container(p(10, 66, 10)).and_then(|c| c.slots[0]),
            Some((diamond, 2))
        );
        assert_eq!(
            engine.get_container(p(10, 65, 10)).and_then(|c| c.slots[0]),
            Some((diamond, 1))
        );

        // Ticks 2..8: on cooldown, no push yet
        for _ in 0..7 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            engine.get_container(p(10, 64, 10)).and_then(|c| c.slots[0]),
            None
        );

        // Tick 9: cooldown expires -> pushes 1 to bottom chest and pulls 2nd diamond from top chest!
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            engine.get_container(p(10, 64, 10)).and_then(|c| c.slots[0]),
            Some((diamond, 1))
        );
        assert_eq!(
            engine.get_container(p(10, 66, 10)).and_then(|c| c.slots[0]),
            Some((diamond, 1))
        );
        Ok(())
    }

    #[test]
    fn dispenser_dropper_lamp_target_and_powered_rail() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let lamp = block_state("redstone_lamp")?;
        let lever = opt(
            with_property(block_state("lever")?, "face", "floor"),
            "lever floor",
        )?;
        let dispenser = opt(
            with_property(block_state("dispenser")?, "facing", "east"),
            "dispenser east",
        )?;

        werr(world.set_block(p(0, 63, 0), stone))?;
        werr(world.set_block(p(1, 63, 0), stone))?;
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), lever)?;
        set_and_place(&mut world, &mut engine, &mut entities, p(1, 64, 0), lamp)?;

        // Lamp turns on immediately, turns off after 4 ticks
        werr(engine.toggle_lever(&mut world, &mut entities, p(0, 64, 0)))?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("true")
        );
        werr(engine.toggle_lever(&mut world, &mut entities, p(0, 64, 0)))?;
        for _ in 0..3 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("true")
        );
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("false")
        );

        // Dispenser with water_bucket places water at (6, 64, 0) after 4 ticks
        let water_bucket = opt(items::item_from_name("water_bucket"), "water_bucket")?;
        let bucket = opt(items::item_from_name("bucket"), "bucket")?;
        let mut disp_inv = ContainerState::with_size(9);
        disp_inv.slots[0] = Some((water_bucket, 1));
        engine.set_container(p(5, 64, 0), disp_inv);
        werr(world.set_block(p(4, 63, 0), stone))?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(5, 64, 0),
            dispenser,
        )?;
        set_and_place(&mut world, &mut engine, &mut entities, p(4, 64, 0), lever)?;
        werr(engine.toggle_lever(&mut world, &mut entities, p(4, 64, 0)))?;
        for _ in 0..4 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            state_to_block(werr(world.get_block(p(6, 64, 0)))?),
            block_from_name("water")
        );
        assert_eq!(
            engine.get_container(p(5, 64, 0)).and_then(|c| c.slots[0]),
            Some((bucket, 1))
        );

        // Target block bullseye hit -> power 15 for 20 ticks
        let target = block_state("target")?;
        set_and_place(&mut world, &mut engine, &mut entities, p(8, 64, 0), target)?;
        let sig = werr(engine.hit_target(
            &mut world,
            &mut entities,
            ProjectileHit {
                hit_pos: p(8, 64, 0),
                hit_face: Direction::North,
                hit_location: [8.5, 64.5, 0.0],
                is_arrow: true,
                is_on_fire: false,
            },
        ))?;
        assert_eq!(sig, 15);
        assert_eq!(
            get_property(werr(world.get_block(p(8, 64, 0)))?, "power"),
            Some("15")
        );
        for _ in 0..20 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(8, 64, 0)))?, "power"),
            Some("0")
        );
        Ok(())
    }

    fn push_nbt_str(out: &mut Vec<u8>, s: &str) {
        let len = s.len() as u16;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    fn build_container_nbt(items_spec: &[(&str, u8, u8)], named_root: bool) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(10); // TAG_Compound
        if named_root {
            push_nbt_str(&mut out, "");
        }
        out.push(9); // TAG_List
        push_nbt_str(&mut out, "Items");
        out.push(10); // element TAG_Compound
        out.extend_from_slice(&(items_spec.len() as i32).to_be_bytes());
        for &(id, count, slot) in items_spec {
            out.push(1); // TAG_Byte
            push_nbt_str(&mut out, "Slot");
            out.push(slot);
            out.push(8); // TAG_String
            push_nbt_str(&mut out, "id");
            push_nbt_str(&mut out, id);
            out.push(3); // TAG_Int
            push_nbt_str(&mut out, "count");
            out.extend_from_slice(&i32::from(count).to_be_bytes());
            out.push(0); // TAG_End item compound
        }
        out.push(0); // TAG_End root compound
        out
    }

    #[test]
    fn nbt_container_comparator_signal() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let hopper = block_state("hopper")?;
        let chest = block_state("chest")?;
        let comparator = opt(
            with_property(block_state("comparator")?, "facing", "west"),
            "comparator west",
        )?;

        for x in 0..=4 {
            werr(world.set_block(p(x, 63, 0), stone))?;
        }

        // Hopper (5 slots): 23 stone (max_stack 64) -> floor(1 + (23/(5*64))*14) = 2
        let nbt_hopper = build_container_nbt(&[("minecraft:stone", 23, 0)], true);
        werr(world.set_block_entity(BlockEntityRecord {
            pos: p(0, 64, 0),
            be_type: ironleaf_model::BlockEntityTypeId(0),
            nbt_payload: nbt_hopper,
        }))?;
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 64, 0), hopper)?;
        engine.remove_container(p(0, 64, 0));
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(1, 64, 0),
            comparator,
        )?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(engine.get_comparator_signal(p(1, 64, 0)), 2);

        // Chest (27 slots), unnamed network NBT: 2 non-stackable diamond swords -> floor(1 + (2/27)*14) = 2
        let nbt_chest = build_container_nbt(
            &[
                ("minecraft:diamond_sword", 1, 0),
                ("minecraft:diamond_sword", 1, 1),
            ],
            false,
        );
        werr(world.set_block_entity(BlockEntityRecord {
            pos: p(3, 64, 0),
            be_type: ironleaf_model::BlockEntityTypeId(0),
            nbt_payload: nbt_chest,
        }))?;
        set_and_place(&mut world, &mut engine, &mut entities, p(3, 64, 0), chest)?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(4, 64, 0),
            comparator,
        )?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(engine.get_comparator_signal(p(4, 64, 0)), 2);
        Ok(())
    }

    #[test]
    fn tnt_max_explosions_per_tick_defers_excess() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();
        let tnt = block_state("tnt")?;

        // Ignite 20 TNT blocks at the same tick (all fuse = 80).
        for i in 0..20_i32 {
            let pos = p(i * 2, 64, 0);
            werr(world.set_block(pos, tnt))?;
            assert!(werr(engine.ignite_tnt(
                &mut world,
                &mut entities,
                pos,
                false
            ))?);
        }
        assert_eq!(engine.primed_tnt().len(), 20);

        for _ in 0..(TNT_FUSE_TICKS - 1) {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(entities.explosions.len(), 0);

        // On tick 80: at most 16 explode, 4 deferred with fuse = 1.
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(entities.explosions.len(), MAX_EXPLOSIONS_PER_TICK);
        assert_eq!(engine.primed_tnt().len(), 4);
        assert!(engine.primed_tnt().iter().all(|t| t.fuse == 1));

        // On tick 81: remaining 4 detonate.
        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(entities.explosions.len(), 20);
        assert!(engine.primed_tnt().is_empty());
        Ok(())
    }

    #[test]
    fn torch_break_and_replace_clears_burnout_and_pending_ticks() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let wire = block_state("redstone_wire")?;
        let wall_torch = opt(
            with_property(block_state("redstone_wall_torch")?, "facing", "east"),
            "wall torch east",
        )?;

        werr(world.set_block(p(0, 64, 0), stone))?;
        werr(world.set_block(p(1, 65, 0), stone))?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(1, 64, 0),
            wall_torch,
        )?;
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 65, 0), wire)?;

        for _ in 0..80 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert!(
            engine
                .events()
                .iter()
                .any(|e| matches!(e, RedstoneEvent::TorchBurnout { pos } if *pos == p(1, 64, 0))),
            "expected burnout before breaking"
        );
        assert!(engine.pending_ticks_len() > 0);

        // Break the burned-out torch -> clears pending ticks and burnout history at (1,64,0).
        let old = werr(world.get_block(p(1, 64, 0)))?;
        werr(world.set_block(p(1, 64, 0), VanillaBlockState::AIR))?;
        werr(engine.on_block_removed(&mut world, &mut entities, p(1, 64, 0), old))?;
        assert_eq!(engine.pending_ticks_len(), 0);

        // Disconnect feedback wire and replace fresh torch -> toggles normally in 2 ticks.
        let old_wire = werr(world.get_block(p(0, 65, 0)))?;
        werr(world.set_block(p(0, 65, 0), VanillaBlockState::AIR))?;
        werr(engine.on_block_removed(&mut world, &mut entities, p(0, 65, 0), old_wire))?;

        let lever = opt(
            with_property(block_state("lever")?, "face", "floor"),
            "lever floor",
        )?;
        werr(world.set_block(p(0, 63, 0), stone))?;
        set_and_place(&mut world, &mut engine, &mut entities, p(0, 65, 0), lever)?;
        werr(engine.toggle_lever(&mut world, &mut entities, p(0, 65, 0)))?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(1, 64, 0),
            wall_torch,
        )?;

        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("false")
        );

        // Turn lever off -> cleared burnout history allows immediate relight after 2 ticks.
        werr(engine.toggle_lever(&mut world, &mut entities, p(0, 65, 0)))?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("true")
        );
        Ok(())
    }

    #[test]
    fn dispenser_water_bucket_evaporates_in_nether() -> Result<(), String> {
        let mut world = MemWorld::new();
        world.dimension = DimensionId::Nether;
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let dispenser = opt(
            with_property(block_state("dispenser")?, "facing", "east"),
            "dispenser east",
        )?;
        let lever = opt(
            with_property(block_state("lever")?, "face", "floor"),
            "lever floor",
        )?;
        let water_bucket = opt(items::item_from_name("water_bucket"), "water_bucket")?;
        let bucket = opt(items::item_from_name("bucket"), "bucket")?;

        werr(world.set_block(p(4, 63, 0), stone))?;
        let mut disp_inv = ContainerState::with_size(9);
        disp_inv.slots[0] = Some((water_bucket, 1));
        engine.set_container(p(5, 64, 0), disp_inv);
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(5, 64, 0),
            dispenser,
        )?;
        set_and_place(&mut world, &mut engine, &mut entities, p(4, 64, 0), lever)?;
        werr(engine.toggle_lever(&mut world, &mut entities, p(4, 64, 0)))?;
        for _ in 0..4 {
            werr(engine.tick(&mut world, &mut entities))?;
        }

        assert!(is_air(werr(world.get_block(p(6, 64, 0)))?));
        assert_eq!(
            engine.get_container(p(5, 64, 0)).and_then(|c| c.slots[0]),
            Some((bucket, 1))
        );
        assert!(
            entities
                .level_events
                .contains(&(p(6, 64, 0), LEVEL_EVENT_WATER_EVAPORATING, 0))
        );
        Ok(())
    }

    #[test]
    fn pre_powered_lever_placement_and_removal_updates_support_wall_torch() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        let stone = block_state("stone")?;
        let wall_torch = opt(
            with_property(block_state("redstone_wall_torch")?, "facing", "east"),
            "wall torch east",
        )?;
        let powered_lever = opt(
            with_property(
                opt(
                    with_property(block_state("lever")?, "face", "floor"),
                    "lever floor",
                )?,
                "powered",
                "true",
            ),
            "powered lever",
        )?;

        werr(world.set_block(p(0, 64, 0), stone))?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(1, 64, 0),
            wall_torch,
        )?;
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("true")
        );

        // Place pre-powered lever on support block (0, 64, 0) -> wall torch turns off in 2 ticks.
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(0, 65, 0),
            powered_lever,
        )?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("false")
        );

        // Break pre-powered lever -> wall torch relights in 2 ticks.
        let old = werr(world.get_block(p(0, 65, 0)))?;
        werr(world.set_block(p(0, 65, 0), VanillaBlockState::AIR))?;
        werr(engine.on_block_removed(&mut world, &mut entities, p(0, 65, 0), old))?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(p(1, 64, 0)))?, "lit"),
            Some("true")
        );
        Ok(())
    }

    #[test]
    fn hopper_chain_cooldown_dispenser_projectiles_and_tnt_gravity_work() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut engine = RedstoneEngine::new();
        let mut entities = MockEntities::default();

        // 1. Hopper chain A -> B -> C: item must NOT teleport across B in 1 tick!
        let hopper_east = opt(
            with_property(block_state("hopper")?, "facing", "east"),
            "hopper east",
        )?;
        let diamond = opt(items::item_from_name("diamond"), "diamond")?;
        let mut ha = ContainerState::with_size(5);
        ha.slots[0] = Some((diamond, 1));
        engine.set_container(p(0, 64, 0), ha);
        engine.set_container(p(1, 64, 0), ContainerState::with_size(5));
        engine.set_container(p(2, 64, 0), ContainerState::with_size(5));
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(0, 64, 0),
            hopper_east,
        )?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(1, 64, 0),
            hopper_east,
        )?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(2, 64, 0),
            hopper_east,
        )?;

        werr(engine.tick(&mut world, &mut entities))?;
        assert_eq!(
            engine.get_container(p(1, 64, 0)).and_then(|c| c.slots[0]),
            Some((diamond, 1))
        );
        assert_eq!(
            engine.get_container(p(2, 64, 0)).and_then(|c| c.slots[0]),
            None
        );

        // 2. Dispenser fires wind_charge & splash_potion & arrow into dispensed_projectiles
        let wind_charge = opt(items::item_from_name("wind_charge"), "wind_charge")?;
        let splash_potion = opt(items::item_from_name("splash_potion"), "splash_potion")?;
        let dispenser = opt(
            with_property(block_state("dispenser")?, "facing", "east"),
            "dispenser east",
        )?;
        let lever = opt(
            with_property(block_state("lever")?, "face", "floor"),
            "lever",
        )?;
        let stone = block_state("stone")?;
        werr(world.set_block(p(10, 63, 0), stone))?;
        let mut disp_inv = ContainerState::with_size(9);
        disp_inv.slots[0] = Some((wind_charge, 1));
        disp_inv.slots[1] = Some((splash_potion, 1));
        engine.set_container(p(11, 64, 0), disp_inv);
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(11, 64, 0),
            dispenser,
        )?;
        set_and_place(&mut world, &mut engine, &mut entities, p(10, 64, 0), lever)?;
        werr(engine.toggle_lever(&mut world, &mut entities, p(10, 64, 0)))?;
        for _ in 0..4 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        let projs = engine.take_dispensed_projectiles();
        assert_eq!(projs.len(), 1);
        assert!(projs[0].velocity[0] > 0.0);

        // 3. Primed TNT falls with gravity and lands on stone floor
        werr(world.set_block(p(20, 60, 0), stone))?;
        let tnt_block = block_state("tnt")?;
        set_and_place(
            &mut world,
            &mut engine,
            &mut entities,
            p(20, 66, 0),
            tnt_block,
        )?;
        assert!(werr(engine.ignite_tnt(
            &mut world,
            &mut entities,
            p(20, 66, 0),
            false
        ))?);
        let initial_y = engine.primed_tnt()[0].pos[1];
        for _ in 0..30 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        let landed_y = engine.primed_tnt()[0].pos[1];
        assert!(landed_y < initial_y);
        assert!((landed_y - 61.0).abs() < 1e-4);

        // 4. CopperBulbBlock rising-edge flip and comparator analog output (15 / 0)
        let bulb_pos = p(30, 64, 0);
        let bulb_lever = p(29, 64, 0);
        let bulb_comp = p(31, 64, 0);
        werr(world.set_block(p(29, 63, 0), stone))?;
        werr(world.set_block(p(31, 63, 0), stone))?;
        let bulb = block_state("copper_bulb")?;
        let comp = opt(
            with_property(block_state("comparator")?, "facing", "west"),
            "comparator west",
        )?;
        set_and_place(&mut world, &mut engine, &mut entities, bulb_pos, bulb)?;
        set_and_place(&mut world, &mut engine, &mut entities, bulb_comp, comp)?;
        set_and_place(&mut world, &mut engine, &mut entities, bulb_lever, lever)?;
        assert_eq!(
            engine.get_analog_output_signal(&world, bulb_pos, Direction::East),
            0
        );

        // Rising edge 1 -> LIT=true, POWERED=true, comparator=15
        werr(engine.toggle_lever(&mut world, &mut entities, bulb_lever))?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        let s1 = world.get_block(bulb_pos).map_err(|e| format!("{e:?}"))?;
        assert!(get_bool_prop(s1, "lit"));
        assert!(get_bool_prop(s1, "powered"));
        assert_eq!(
            engine.get_analog_output_signal(&world, bulb_pos, Direction::East),
            15
        );
        assert_eq!(engine.get_comparator_signal(bulb_comp), 15);

        // Falling edge -> LIT stays true, POWERED=false
        werr(engine.toggle_lever(&mut world, &mut entities, bulb_lever))?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        let s2 = world.get_block(bulb_pos).map_err(|e| format!("{e:?}"))?;
        assert!(get_bool_prop(s2, "lit"));
        assert!(!get_bool_prop(s2, "powered"));
        assert_eq!(engine.get_comparator_signal(bulb_comp), 15);

        // Rising edge 2 -> LIT=false, POWERED=true, comparator=0
        werr(engine.toggle_lever(&mut world, &mut entities, bulb_lever))?;
        for _ in 0..2 {
            werr(engine.tick(&mut world, &mut entities))?;
        }
        let s3 = world.get_block(bulb_pos).map_err(|e| format!("{e:?}"))?;
        assert!(!get_bool_prop(s3, "lit"));
        assert!(get_bool_prop(s3, "powered"));
        assert_eq!(
            engine.get_analog_output_signal(&world, bulb_pos, Direction::East),
            0
        );
        assert_eq!(engine.get_comparator_signal(bulb_comp), 0);
        Ok(())
    }

    #[test]
    fn vibration_travel_calibration_cooldown_and_wool() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        for (i, event) in [
            "step",
            "splash",
            "projectile_shoot",
            "elytra_glide",
            "equip",
            "shear",
            "entity_damage",
            "eat",
            "block_close",
            "block_open",
            "block_change",
            "block_destroy",
            "block_place",
            "teleport",
            "explode",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(sculk::frequency(event), Some((i + 1) as u8));
        }
        assert_eq!(sculk::frequency("resonate_16"), None);
        let sensor = p(0, 64, 0);
        let source = p(4, 64, 0);
        set_and_place(
            &mut world,
            &mut rs,
            &mut ev,
            sensor,
            block_state("sculk_sensor")?,
        )?;
        set_and_place(
            &mut world,
            &mut rs,
            &mut ev,
            p(0, 64, 2),
            block_state("sculk_shrieker")?,
        )?;
        werr(world.set_block(p(2, 64, 0), block_state("white_wool")?))?;
        rs.game_event(source, "step", true);
        for _ in 0..5 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert_eq!(rs.get_signal(&world, sensor, Direction::West), 0);
        werr(world.set_block(p(2, 64, 0), VanillaBlockState::AIR))?;
        rs.game_event(source, "step", true);
        rs.player_event(source, "block_place", [42; 16]);
        for _ in 0..3 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert_eq!(rs.get_signal(&world, sensor, Direction::West), 0);
        werr(rs.tick(&mut world, &mut ev))?;
        assert_eq!(rs.get_signal(&world, sensor, Direction::West), 8);
        assert_eq!(
            rs.get_analog_output_signal(&world, sensor, Direction::West),
            13
        );
        let shrieker = p(0, 64, 2);
        assert_eq!(rs.sculk_snapshot().pending[&shrieker].owner, Some([42; 16]));
        werr(rs.tick(&mut world, &mut ev))?;
        assert!(!get_bool_prop(
            werr(world.get_block(shrieker))?,
            "shrieking"
        ));
        werr(rs.tick(&mut world, &mut ev))?;
        assert_eq!(rs.sculk_snapshot().active.get(&shrieker), Some(&[42; 16]));
        assert!(get_bool_prop(
            werr(world.get_block(p(0, 64, 2)))?,
            "shrieking"
        ));
        for _ in 0..28 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(sensor))?, "sculk_sensor_phase"),
            Some("cooldown")
        );
        for _ in 0..10 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert_eq!(
            get_property(werr(world.get_block(sensor))?, "sculk_sensor_phase"),
            Some("inactive")
        );
        let calibrated = block_state("calibrated_sculk_sensor")?;
        set_and_place(&mut world, &mut rs, &mut ev, sensor, calibrated)?;
        let back = state_facing(calibrated).ok_or("facing")?.opposite();
        werr(world.set_block(back.offset(sensor), block_state("redstone_block")?))?;
        rs.game_event(source, "step", false);
        for _ in 0..4 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert_eq!(
            rs.get_analog_output_signal(&world, sensor, Direction::West),
            0
        );
        rs.game_event(source, "explode", false);
        for _ in 0..4 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert_eq!(
            rs.get_analog_output_signal(&world, sensor, Direction::West),
            15
        );
        Ok(())
    }

    #[test]
    fn crafter_transmutation_keeps_source_and_dropped_output() -> Result<(), String> {
        use crate::vanilla_recipes::{ContainerSlotData, CraftingSlotItem};
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        let pos = p(0, 64, 0);
        let crafter = block_state("crafter")?;
        set_and_place(&mut world, &mut rs, &mut ev, pos, crafter)?;
        let item = |name: &str| items::item_from_name(name).ok_or_else(|| name.to_owned());
        let box_item = item("shulker_box")?;
        let slots = &mut rs.get_container_mut(pos).ok_or("crafter")?.slots;
        slots[2] = Some((box_item, 1));
        slots[3] = Some((item("cyan_dye")?, 1));
        let contents = vec![ContainerSlotData {
            slot: 4,
            item: item("apple")?,
            count: 3,
            damage: 0,
        }];
        rs.set_slot_protected(pos, 2, true);
        rs.set_automation_input(
            pos,
            2,
            Some(CraftingSlotItem::with_container(box_item, contents.clone())),
        );
        werr(rs.craft(&mut world, &mut ev, pos, crafter, &mut NeighborQueue::new()))?;
        let outputs = rs.take_recipe_outputs();
        let (out, source) = outputs.first().ok_or("recipe")?;
        assert_eq!(*source, Some(StackOrigin::Slot(pos, 2)));
        assert_eq!(out.item, item("cyan_shulker_box")?);
        assert_eq!(out.dynamic_data.container_contents, contents);
        assert_eq!(
            rs.take_ejected_stacks().first().map(|x| x.1),
            Some(StackOrigin::Recipe(0))
        );
        Ok(())
    }

    #[test]
    fn crafter_pulse_and_hopper_partial_pickup() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        let pos = p(0, 64, 0);
        let log = items::item_from_name("oak_log").ok_or("log")?;
        let planks = items::item_from_name("oak_planks").ok_or("planks")?;
        set_and_place(&mut world, &mut rs, &mut ev, pos, block_state("crafter")?)?;
        rs.get_container_mut(pos).ok_or("crafter")?.slots[0] = Some((log, 2));
        rs.set_crafter_disabled(pos, 0b110);
        assert_eq!(rs.get_analog_output_signal(&world, pos, Direction::East), 3);
        set_and_place(
            &mut world,
            &mut rs,
            &mut ev,
            p(1, 64, 0),
            block_state("redstone_block")?,
        )?;
        for _ in 0..3 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert!(ev.dropped_items.is_empty());
        werr(rs.tick(&mut world, &mut ev))?;
        assert_eq!(
            ev.dropped_items.first().map(|&(i, n, _)| (i, n)),
            Some((planks, 4))
        );
        assert!(get_bool_prop(werr(world.get_block(pos))?, "crafting"));
        for _ in 0..6 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert!(!get_bool_prop(werr(world.get_block(pos))?, "crafting"));
        assert_eq!(
            rs.get_container(pos).ok_or("container")?.slots[0],
            Some((log, 1))
        );
        let hopper = p(5, 64, 0);
        set_and_place(&mut world, &mut rs, &mut ev, hopper, block_state("hopper")?)?;
        let slots = &mut rs.get_container_mut(hopper).ok_or("hopper")?.slots;
        slots.fill(Some((log, 64)));
        slots[3] = Some((log, 62));
        rs.track_ground_stack(17, p(5, 65, 0), log, 10);
        werr(rs.tick(&mut world, &mut ev))?;
        assert_eq!(rs.take_pickups(), [(17, 2)]);
        assert_eq!(rs.hopper_cooldown(hopper), 8);
        Ok(())
    }

    #[test]
    fn sticky_short_pulse_spits_and_clears_head() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        rs.set_defer_block_events(true);
        let mut ev = MockEntities::default();
        let piston = p(0, 64, 0);
        let power = p(-1, 64, 0);
        let stone = block_state("stone")?;
        werr(world.set_block(p(1, 64, 0), stone))?;
        set_and_place(
            &mut world,
            &mut rs,
            &mut ev,
            piston,
            with_property(block_state("sticky_piston")?, "facing", "east").ok_or("facing")?,
        )?;
        set_and_place(
            &mut world,
            &mut rs,
            &mut ev,
            power,
            block_state("redstone_block")?,
        )?;
        assert_eq!(rs.pending_events().count(), 1);
        werr(rs.tick(&mut world, &mut ev))?;
        let old = werr(world.set_block(power, VanillaBlockState::AIR))?;
        werr(rs.on_block_removed(&mut world, &mut ev, power, old))?;
        assert!(rs.pending_events().any(|(_, _, event, _)| event == 2));
        for _ in 0..3 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert_eq!(werr(world.get_block(p(1, 64, 0)))?, VanillaBlockState::AIR);
        assert_eq!(werr(world.get_block(p(2, 64, 0)))?, stone);
        assert!(ev.block_events.iter().any(|&(_, event, _)| event == 2));
        Ok(())
    }

    #[test]
    fn dispenser_waterlogs_collects_and_preserves_overflow() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        let pos = p(0, 64, 0);
        let target = Direction::East.offset(pos);
        let disp = with_property(block_state("dispenser")?, "facing", "east").ok_or("facing")?;
        werr(world.set_block(pos, disp))?;
        werr(world.set_block(target, block_state("oak_slab")?))?;
        for (name, count, wet, remaining) in [
            ("cod_bucket", 1, "true", "bucket"),
            ("bucket", 2, "false", "bucket"),
            ("cow_spawn_egg", 2, "false", "cow_spawn_egg"),
        ] {
            let mut inv = ContainerState::with_size(1);
            inv.slots[0] = Some((items::item_from_name(name).ok_or("item")?, count));
            rs.set_container(pos, inv);
            werr(rs.dispense_from(
                &mut world,
                &mut ev,
                pos,
                disp,
                false,
                &mut NeighborQueue::new(),
            ))?;
            assert_eq!(
                get_property(werr(world.get_block(target))?, "waterlogged"),
                Some(wet)
            );
            assert_eq!(
                rs.get_container(pos).ok_or("inventory")?.slots[0],
                Some((items::item_from_name(remaining).ok_or("item")?, 1))
            );
        }
        assert_eq!(ev.spawned, ["cod", "cow"]);
        assert_eq!(
            ev.dropped_items.first().map(|e| e.0),
            items::item_from_name("water_bucket")
        );
        Ok(())
    }

    #[test]
    fn catalyst_spends_xp_and_summoning_shrieker_warns_once() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        let catalyst = p(0, 64, 0);
        let stone = p(1, 64, 0);
        let shrieker = p(5, 64, 0);
        set_and_place(
            &mut world,
            &mut rs,
            &mut ev,
            catalyst,
            block_state("sculk_catalyst")?,
        )?;
        set_and_place(
            &mut world,
            &mut rs,
            &mut ev,
            shrieker,
            set_bool_prop(block_state("sculk_shrieker")?, "can_summon", true),
        )?;
        werr(world.set_block(stone, block_state("stone")?))?;
        assert!(!rs.absorb_experience(p(9, 64, 0), 1));
        assert!(rs.absorb_experience(stone, 1));
        rs.player_event(shrieker, "step", [77; 16]);
        werr(rs.tick(&mut world, &mut ev))?;
        assert_eq!(werr(world.get_block(stone))?, block_state("sculk")?);
        assert!(get_bool_prop(werr(world.get_block(catalyst))?, "bloom"));
        for _ in 0..89 {
            werr(rs.tick(&mut world, &mut ev))?;
        }
        assert!(!get_bool_prop(werr(world.get_block(catalyst))?, "bloom"));
        assert!(rs.take_shrieker_warnings().is_empty());
        werr(rs.tick(&mut world, &mut ev))?;
        assert_eq!(rs.take_attributed_warnings(), [(shrieker, Some([77; 16]))]);
        assert!(rs.take_shrieker_warnings().is_empty());
        Ok(())
    }

    #[test]
    fn dispenser_uses_water_contents_and_reserves_one_armor_slot() -> Result<(), String> {
        use crate::vanilla_recipes::CraftingSlotItem;
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        let pos = p(0, 64, 0);
        let target = Direction::East.offset(pos);
        let disp = with_property(block_state("dispenser")?, "facing", "east").ok_or("facing")?;
        set_and_place(&mut world, &mut rs, &mut ev, pos, disp)?;
        werr(world.set_block(target, block_state("dirt")?))?;
        let potion = items::item_from_name("potion").ok_or("potion")?;
        let mut input = CraftingSlotItem::simple(potion);
        input.potion = Some(crate::combat_effects::PotionId::WATER);
        rs.set_automation_input(pos, 0, Some(input));
        rs.set_slot_protected(pos, 0, true);
        rs.get_container_mut(pos).ok_or("dispenser")?.slots[0] = Some((potion, 1));
        werr(rs.dispense_from(
            &mut world,
            &mut ev,
            pos,
            disp,
            false,
            &mut NeighborQueue::new(),
        ))?;
        assert_eq!(werr(world.get_block(target))?, block_state("mud")?);
        assert_eq!(
            rs.get_container(pos).ok_or("inventory")?.slots[0].map(|v| v.0),
            items::item_from_name("glass_bottle")
        );
        werr(world.set_block(target, VanillaBlockState::AIR))?;
        let helmet = items::item_from_name("iron_helmet").ok_or("helmet")?;
        rs.get_container_mut(pos).ok_or("inventory")?.slots[0] = Some((helmet, 1));
        rs.set_automation_input(pos, 0, Some(CraftingSlotItem::simple(helmet)));
        rs.offer_armor_slot(target, items::EquipSlot::Head, [9; 16]);
        werr(rs.dispense_from(
            &mut world,
            &mut ev,
            pos,
            disp,
            false,
            &mut NeighborQueue::new(),
        ))?;
        assert_eq!(
            rs.take_equipped_stacks(),
            [([9; 16], items::EquipSlot::Head, StackOrigin::Slot(pos, 0))]
        );
        assert!(rs.get_container(pos).ok_or("inventory")?.slots[0].is_none());
        Ok(())
    }

    #[test]
    fn catalyst_splits_rewards_without_losing_xp_or_overrunning_budget() -> Result<(), String> {
        let mut rs = RedstoneEngine::new();
        let pos = p(0, 64, 0);
        rs.track_sculk(pos, block_state("sculk_catalyst")?);
        let source = p(1, 64, 0);
        assert!(rs.absorb_experience(source, 900));
        assert!(rs.absorb_experience(source, 1123));
        let snapshot = rs.sculk_snapshot();
        assert_eq!(
            snapshot
                .charges
                .iter()
                .map(|c| c.remaining)
                .collect::<Vec<_>>(),
            [1000, 1000, 23]
        );
        assert!(!rs.absorb_experience(source, 32000));
        assert_eq!(snapshot, rs.sculk_snapshot());
        Ok(())
    }

    #[test]
    fn dispenser_tool_wear_only_on_success() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        let pos = p(0, 64, 0);
        let target = Direction::East.offset(pos);
        let disp = with_property(block_state("dispenser")?, "facing", "east").ok_or("facing")?;
        let tool = items::item_from_name("flint_and_steel").ok_or("tool")?;
        let mut inv = ContainerState::with_size(9);
        inv.slots[0] = Some((tool, 1));
        rs.set_container(pos, inv);
        rs.set_tool_damage(pos, 0, Some(items::max_damage(tool) - 1));
        werr(rs.dispense_from(
            &mut world,
            &mut ev,
            pos,
            disp,
            false,
            &mut NeighborQueue::new(),
        ))?;
        assert_eq!(
            rs.get_container(pos).ok_or("inventory")?.slots[0],
            Some((tool, 1))
        );
        werr(world.set_block(target, block_state("candle")?))?;
        werr(rs.dispense_from(
            &mut world,
            &mut ev,
            pos,
            disp,
            false,
            &mut NeighborQueue::new(),
        ))?;
        assert_eq!(rs.get_container(pos).ok_or("inventory")?.slots[0], None);
        assert!(get_bool_prop(werr(world.get_block(target))?, "lit"));
        Ok(())
    }

    #[test]
    fn hopper_can_reach_other_chest_half() -> Result<(), String> {
        let mut world = MemWorld::new();
        let mut rs = RedstoneEngine::new();
        let mut ev = MockEntities::default();
        let left = p(0, 65, 0);
        let right = p(1, 65, 0);
        let hopper = p(0, 64, 0);
        let chest = with_property(block_state("chest")?, "facing", "north").ok_or("facing")?;
        for (pos, side) in [(left, "left"), (right, "right")] {
            werr(world.set_block(pos, with_property(chest, "type", side).ok_or("type")?))?;
            rs.set_container(pos, ContainerState::with_size(27));
        }
        let stone = items::item_from_name("stone").ok_or("item")?;
        assert!(rs.try_insert_into_container(left, stone, 1, Direction::Up, &world));
        assert_eq!(
            rs.get_container(right).ok_or("right")?.slots[0],
            Some((stone, 1))
        );
        assert_eq!(
            rs.get_analog_output_signal(&world, left, Direction::Down),
            1
        );
        set_and_place(&mut world, &mut rs, &mut ev, hopper, block_state("hopper")?)?;
        werr(rs.tick(&mut world, &mut ev))?;
        assert_eq!(
            rs.get_container(hopper).ok_or("hopper")?.slots[0],
            Some((stone, 1))
        );
        assert!(rs.get_container(right).ok_or("right")?.is_empty());
        Ok(())
    }
}
