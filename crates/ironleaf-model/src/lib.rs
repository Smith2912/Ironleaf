//! Original domain contracts v0.1, independent of Minecraft registry numbers,
//! plus clean-room Minecraft Java 26.3 canonical registry wrappers and world traits.
pub const CONTRACT_VERSION: u32 = 1;

pub mod blocks;
pub mod items;
pub mod java_numeric;
pub mod tags;
pub mod xoroshiro;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

/// Original internal identity; never a Java or Bedrock registry number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockState(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldError {
    Unavailable,
    Capacity,
}

/// Reads never load chunks; writes fail atomically and return previous state.
pub trait BlockWorld {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError>;
    fn set_block(
        &mut self,
        position: BlockPos,
        state: BlockState,
    ) -> Result<BlockState, WorldError>;
}

// ---------------------------------------------------------------------------
// Canonical MC 26.3 Registry Newtypes (Protocol 777, Data Version 5023)
// ---------------------------------------------------------------------------

pub const VANILLA_BLOCK_STATE_COUNT: usize = 35_723;
pub const MAX_VANILLA_BLOCK_STATE: u32 = 35_722;
pub const BLOCK_COUNT: usize = 1_286;
pub const MAX_BLOCK_ID: u16 = 1_285;
pub const VANILLA_ITEM_COUNT: usize = 1_658;
pub const MAX_VANILLA_ITEM_ID: u32 = 1_657;
pub const FLUID_COUNT: usize = 5;
pub const BLOCK_ENTITY_TYPE_COUNT: usize = 49;
pub const BIOME_COUNT: usize = 67;
pub const MAX_BIOME_ID: u16 = 66;

/// Canonical MC 26.3 global block state palette ID (`0..=35722`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct VanillaBlockState(pub u32);

impl VanillaBlockState {
    pub const AIR: Self = Self(0);

    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 <= MAX_VANILLA_BLOCK_STATE
    }

    #[inline]
    pub const fn from_raw(raw: u32) -> Option<Self> {
        if raw <= MAX_VANILLA_BLOCK_STATE {
            Some(Self(raw))
        } else {
            None
        }
    }

    #[inline]
    pub const fn as_block_state(self) -> BlockState {
        BlockState(self.0)
    }

    #[inline]
    pub const fn from_block_state(state: BlockState) -> Option<Self> {
        Self::from_raw(state.0)
    }
}

/// Canonical MC 26.3 block type ID (`0..=1285`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BlockId(pub u16);

impl BlockId {
    pub const AIR: Self = Self(0);

    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 <= MAX_BLOCK_ID
    }

    #[inline]
    pub const fn from_raw(raw: u16) -> Option<Self> {
        if raw <= MAX_BLOCK_ID {
            Some(Self(raw))
        } else {
            None
        }
    }
}

/// Canonical MC 26.3 item registry ID (`0..=1657`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct VanillaItemId(pub u32);

impl VanillaItemId {
    pub const AIR: Self = Self(0);

    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 <= MAX_VANILLA_ITEM_ID
    }

    #[inline]
    pub const fn from_raw(raw: u32) -> Option<Self> {
        if raw <= MAX_VANILLA_ITEM_ID {
            Some(Self(raw))
        } else {
            None
        }
    }
}

/// Canonical MC 26.3 fluid registry ID (`0..=4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FluidId(pub u8);

impl FluidId {
    pub const EMPTY: Self = Self(0);
    pub const FLOWING_WATER: Self = Self(1);
    pub const WATER: Self = Self(2);
    pub const FLOWING_LAVA: Self = Self(3);
    pub const LAVA: Self = Self(4);

    #[inline]
    pub const fn is_valid(self) -> bool {
        (self.0 as usize) < FLUID_COUNT
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn is_water(self) -> bool {
        self.0 == 1 || self.0 == 2
    }

    #[inline]
    pub const fn is_lava(self) -> bool {
        self.0 == 3 || self.0 == 4
    }

    #[inline]
    pub const fn is_still(self) -> bool {
        self.0 == 2 || self.0 == 4
    }

    #[inline]
    pub const fn name(self) -> &'static str {
        match self.0 {
            0 => "empty",
            1 => "flowing_water",
            2 => "water",
            3 => "flowing_lava",
            4 => "lava",
            _ => "unknown",
        }
    }
}

/// Canonical MC 26.3 block entity type ID (`0..=48`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BlockEntityTypeId(pub u16);

impl BlockEntityTypeId {
    #[inline]
    pub const fn is_valid(self) -> bool {
        (self.0 as usize) < BLOCK_ENTITY_TYPE_COUNT
    }

    #[inline]
    pub fn name(self) -> Option<&'static str> {
        blocks::block_entity_type_name(self)
    }
}

/// Canonical MC 26.3 biome registry ID (`0..=66`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BiomeId(pub u16);

impl BiomeId {
    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 <= MAX_BIOME_ID
    }

    #[inline]
    pub const fn from_raw(raw: u16) -> Option<Self> {
        if raw <= MAX_BIOME_ID {
            Some(Self(raw))
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Dimension Identity & Vertical Geometry
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum DimensionId {
    #[default]
    Overworld,
    Nether,
    End,
}

impl DimensionId {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Overworld => "minecraft:overworld",
            Self::Nether => "minecraft:the_nether",
            Self::End => "minecraft:the_end",
        }
    }

    #[inline]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "minecraft:overworld" | "overworld" => Some(Self::Overworld),
            "minecraft:the_nether" | "the_nether" | "nether" => Some(Self::Nether),
            "minecraft:the_end" | "the_end" | "end" => Some(Self::End),
            _ => None,
        }
    }

    #[inline]
    pub const fn geometry(self) -> DimensionGeometry {
        match self {
            Self::Overworld => DimensionGeometry::OVERWORLD,
            Self::Nether => DimensionGeometry::NETHER,
            Self::End => DimensionGeometry::END,
        }
    }

    #[inline]
    pub const fn coordinate_scale(self) -> f64 {
        match self {
            Self::Nether => 8.0,
            Self::Overworld | Self::End => 1.0,
        }
    }

    #[inline]
    pub const fn has_skylight(self) -> bool {
        self.geometry().has_skylight
    }

    #[inline]
    pub const fn has_ceiling(self) -> bool {
        matches!(self, Self::Nether)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DimensionGeometry {
    pub min_y: i32,
    pub height: u16,
    pub section_count: usize,
    /// End and Nether share vertical bounds but only the End carries sky light.
    pub has_skylight: bool,
}

impl DimensionGeometry {
    pub const OVERWORLD: Self = Self {
        has_skylight: true,
        min_y: -64,
        height: 384,
        section_count: 24,
    };
    pub const NETHER: Self = Self {
        has_skylight: false,
        min_y: 0,
        height: 256,
        section_count: 16,
    };
    pub const END: Self = Self {
        has_skylight: true,
        min_y: 0,
        height: 256,
        section_count: 16,
    };

    #[inline]
    pub const fn new(min_y: i32, height: u16) -> Option<Self> {
        if height == 0 || !height.is_multiple_of(16) || min_y.rem_euclid(16) != 0 {
            return None;
        }
        let section_count = (height / 16) as usize;
        if section_count > 30 {
            return None;
        }
        Some(Self {
            min_y,
            height,
            section_count,
            // Preserve the legacy default for callers supplying only bounds.
            has_skylight: !(min_y == 0 && height == 256),
        })
    }

    #[inline]
    pub const fn max_y(self) -> i32 {
        self.min_y + (self.height as i32)
    }

    #[inline]
    pub const fn light_layer_count(self) -> usize {
        self.section_count + 2
    }

    #[inline]
    pub const fn all_light_layers_mask(self) -> u32 {
        let layers = self.light_layer_count();
        if layers >= 32 {
            u32::MAX
        } else {
            (1_u32 << layers) - 1
        }
    }

    #[inline]
    pub const fn contains_y(self, y: i32) -> bool {
        y >= self.min_y && y < self.max_y()
    }

    #[inline]
    pub const fn section_coords(self, y: i32) -> Option<(usize, usize)> {
        if !self.contains_y(y) {
            return None;
        }
        let y_off = (y - self.min_y) as usize;
        Some((y_off >> 4, y_off & 15))
    }
}

// ---------------------------------------------------------------------------
// Abstract World, Block-Entity, Biome, Light & Entity Traits for `ironleaf-sim`
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockEntityRecord {
    pub pos: BlockPos,
    pub be_type: BlockEntityTypeId,
    pub nbt_payload: Vec<u8>,
}

pub trait BlockEntityData {
    fn be_type(&self) -> BlockEntityTypeId;
    fn pos(&self) -> BlockPos;
    fn container_len(&self) -> usize {
        0
    }
    fn container_slot(&self, _slot: usize) -> Option<(VanillaItemId, u8)> {
        None
    }
    fn set_container_slot(&mut self, _slot: usize, _stack: Option<(VanillaItemId, u8)>) -> bool {
        false
    }
    fn comparator_signal(&self) -> u8 {
        0
    }
    fn to_record(&self) -> BlockEntityRecord;
}

/// Canonical block/world access trait decoupled from storage/integration crates.
pub trait WorldAccess {
    /// Whether the simulation has current block data for this position.
    fn is_position_loaded(&self, pos: BlockPos) -> bool {
        self.geometry().contains_y(pos.y)
    }
    /// A cached block can be visible outside every player's simulation
    /// window. Standalone worlds default to their loaded terrain.
    fn is_mob_ticking(&self, pos: BlockPos) -> bool {
        self.is_position_loaded(pos)
    }
    /// Natural spawning needs both active terrain and completed lighting.
    fn is_spawnable_chunk(&self, pos: BlockPos) -> bool {
        self.is_mob_ticking(pos)
    }
    /// Minimum X/Z and maximum X/Z of the playable region.
    fn world_border(&self) -> [[f64; 2]; 2] {
        [[-29_999_984.0; 2], [29_999_984.0; 2]]
    }
    fn dimension(&self) -> DimensionId;
    fn geometry(&self) -> DimensionGeometry {
        self.dimension().geometry()
    }
    fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError>;
    fn set_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError>;
    fn get_block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord>;
    fn set_block_entity(&mut self, record: BlockEntityRecord) -> Result<(), WorldError>;
    fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntityRecord>;

    fn schedule_block_tick(&mut self, _pos: BlockPos, _delay: u32, _priority: i8) {}
    fn schedule_fluid_tick(&mut self, _pos: BlockPos, _delay: u32, _priority: i8) {}
    fn world_tick(&self) -> u64 {
        0
    }
    /// Completed lighting for simulation decisions, when available.
    fn local_light(&self) -> Option<&dyn LightLookup> {
        None
    }
    fn day_time(&self) -> u64 {
        0
    }
    /// Implementations with a portal index visit candidate blocks and return
    /// true, including when the queried square contains no portal.
    fn visit_portal_pois(
        &self,
        _center: BlockPos,
        _radius: i32,
        _visit: &mut dyn FnMut(BlockPos),
    ) -> bool {
        false
    }
    /// Whether a broken block generates new loot. Pre-existing contents are
    /// transferred independently of this switch.
    fn block_drops_enabled(&self) -> bool {
        true
    }
    fn fire_spread_enabled(&self) -> bool {
        true
    }
    fn is_raining(&self) -> bool {
        false
    }
    fn is_thundering(&self) -> bool {
        false
    }
    fn sky_darkness(&self) -> u8 {
        0
    }
    fn spawn_pos(&self) -> BlockPos {
        BlockPos { x: 0, y: 64, z: 0 }
    }
}

pub trait BiomeLookup {
    fn biome_at(&self, pos: BlockPos) -> Option<BiomeId>;
}

pub trait LightLookup {
    fn sky_light(&self, pos: BlockPos) -> u8;
    fn block_light(&self, pos: BlockPos) -> u8;

    #[inline]
    fn raw_brightness(&self, pos: BlockPos, sky_darkness: u8) -> u8 {
        self.sky_light(pos)
            .saturating_sub(sky_darkness)
            .max(self.block_light(pos))
    }
}

pub trait EntityWorldAccess {
    fn mob_died(&mut self, _id: i32) {}
    fn projectile_landed(&mut self, _pos: [f64; 3], _owner: Option<i32>) {}
    fn shear_at(&mut self, _pos: BlockPos, _seed: u64) -> bool {
        false
    }

    /// Returns false when the host cannot create this entity.
    fn spawn_dispensed_entity(&mut self, _pos: [f64; 3], _name: &str) -> bool {
        false
    }

    /// Notify the host of a powered activation. Command permissions and
    /// configured command data belong to the server.
    fn activate_command_minecart(&mut self, _id: i32, _rail: BlockPos) {}
    fn spawn_item(
        &mut self,
        pos: [f64; 3],
        item: VanillaItemId,
        count: u8,
    ) -> Result<u64, WorldError>;
    fn spawn_xp_orb(&mut self, pos: [f64; 3], amount: u32) -> Result<u64, WorldError>;
    fn spawn_falling_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<u64, WorldError>;
    fn trigger_explosion(
        &mut self,
        pos: [f64; 3],
        power: f32,
        fire: bool,
        break_blocks: bool,
    ) -> Result<(), WorldError>;
    fn emit_block_event(&mut self, pos: BlockPos, event_id: u8, param: u8);
    fn emit_sound(&mut self, pos: [f64; 3], sound_id: u16, volume: f32, pitch: f32);
    fn emit_level_event(&mut self, pos: BlockPos, event_id: u32, data: i32);
}
