//! Clean-room MC 26.3 (`70d65961` / `2b0e90a6`) Phase B+E structures:
//! - 21 `StructureSet`s (`RandomSpread` linear/triangular + `ConcentricRings` for Strongholds)
//! - 52 `Structure`s (`28` Jigsaw + `24` dedicated across Overworld/Nether/End)
//! - 245 `TemplatePool`s, 40 `ProcessorList`s (all 4 `processor_type`s), 1,511 NBT templates
//! - `JigsawPlacement`, 15 dedicated structure builders, `Beardifier` (`DensityFieldHook`),
//!   and loot chest / spawner metadata emission.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::sync::OnceLock;

use ironleaf_model::{BiomeId, BlockId, ChunkPos, DimensionId, VanillaBlockState, blocks};

use crate::vanilla_biomes::VanillaBiomeSource;
use crate::vanilla_carvers::large_feature_seed;
use crate::vanilla_density::{DensityFieldHook, SamplerContext};
use crate::vanilla_features::{
    GenerationStep, HeightmapType, PlacedFeatureId, WorldGenRegion, WorldgenRandom,
    place_named_placed_feature,
};
use crate::vanilla_noise_defs::LegacyRandomSource;
use crate::vanilla_router::VanillaNoiseRouter;

pub mod data_registries;
pub mod dedicated;
pub mod templates;

pub use crate::vanilla_features::PlacedEntityMeta;
pub use data_registries::{
    ExclusionZone, FrequencyReduction, LiquidSettings, MineshaftType, OceanRuinTemp, POOL_ALIASES,
    POOL_ELEMENTS, PROCESSOR_LIST_COUNT, PROCESSOR_LIST_NAMES, PROCESSOR_LISTS, PROCESSOR_RULES,
    PROCESSORS, ProcessorListId, Projection, RuinedPortalPlacement, STRING_TABLE, STRUCTURE_COUNT,
    STRUCTURE_NAMES, STRUCTURE_SET_COUNT, STRUCTURE_SET_ENTRIES, STRUCTURE_SET_NAMES,
    STRUCTURE_SETS, STRUCTURES, SpreadType, StaticHeightProvider, StaticIntRange,
    StaticJigsawConfig, StaticLocPred, StaticPlacement, StaticPoolAlias, StaticPoolElement,
    StaticPoolElementKind, StaticPosPred, StaticProcessor, StaticProcessorList,
    StaticProcessorRule, StaticRuinedPortalSetup, StaticRulePred, StaticStructure,
    StaticStructureKind, StaticStructureSet, StaticStructureSetEntry, StaticTemplatePool,
    StructureId, StructureSetId, TAG_BLOCK_IDS, TEMPLATE_POOL_COUNT, TEMPLATE_POOL_NAMES,
    TEMPLATE_POOLS, TemplatePoolId, TerrainAdaptation,
};
pub use dedicated::{ProceduralPieceKind, RuinedPortalProps};
pub use templates::{
    ShardBeMarker, ShardEntity, ShardJigsaw, ShardTemplateEntry, TEMPLATE_COUNT, TEMPLATE_NAMES,
    TEMPLATES, TemplateId, TemplateMeta, TemplateShardSlice, template_from_name,
    template_shard_data,
};

pub const STRUCTURE_READ_HORIZON_CHUNKS: i32 = 8;

// ---------------------------------------------------------------------------
// Geometry: BoundingBox, Rotation, Mirror, Transform
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoundingBox {
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub max_z: i32,
}

impl BoundingBox {
    #[inline]
    pub const fn new(
        min_x: i32,
        min_y: i32,
        min_z: i32,
        max_x: i32,
        max_y: i32,
        max_z: i32,
    ) -> Self {
        Self {
            min_x,
            min_y,
            min_z,
            max_x,
            max_y,
            max_z,
        }
    }

    #[inline]
    pub const fn from_chunk(chunk: ChunkPos, min_y: i32, max_y: i32) -> Self {
        let bx = chunk.x << 4;
        let bz = chunk.z << 4;
        Self {
            min_x: bx,
            min_y,
            min_z: bz,
            max_x: bx + 15,
            max_y,
            max_z: bz + 15,
        }
    }

    #[inline]
    pub const fn x_span(self) -> i32 {
        self.max_x - self.min_x + 1
    }

    #[inline]
    pub const fn y_span(self) -> i32 {
        self.max_y - self.min_y + 1
    }

    #[inline]
    pub const fn z_span(self) -> i32 {
        self.max_z - self.min_z + 1
    }

    #[inline]
    pub const fn center(self) -> [i32; 3] {
        [
            self.min_x + (self.max_x - self.min_x) / 2,
            self.min_y + (self.max_y - self.min_y) / 2,
            self.min_z + (self.max_z - self.min_z) / 2,
        ]
    }

    #[inline]
    pub const fn contains(self, x: i32, y: i32, z: i32) -> bool {
        x >= self.min_x
            && x <= self.max_x
            && y >= self.min_y
            && y <= self.max_y
            && z >= self.min_z
            && z <= self.max_z
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        self.max_x >= other.min_x
            && self.min_x <= other.max_x
            && self.max_z >= other.min_z
            && self.min_z <= other.max_z
            && self.max_y >= other.min_y
            && self.min_y <= other.max_y
    }

    #[inline]
    pub const fn intersects_xz(self, min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> bool {
        self.max_x >= min_x && self.min_x <= max_x && self.max_z >= min_z && self.min_z <= max_z
    }

    #[inline]
    pub const fn moved(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self {
            min_x: self.min_x + dx,
            min_y: self.min_y + dy,
            min_z: self.min_z + dz,
            max_x: self.max_x + dx,
            max_y: self.max_y + dy,
            max_z: self.max_z + dz,
        }
    }

    #[inline]
    pub const fn inflated_by(self, amount: i32) -> Self {
        Self {
            min_x: self.min_x - amount,
            min_y: self.min_y - amount,
            min_z: self.min_z - amount,
            max_x: self.max_x + amount,
            max_y: self.max_y + amount,
            max_z: self.max_z + amount,
        }
    }

    #[inline]
    pub const fn encapsulating(self, other: Self) -> Self {
        Self {
            min_x: if self.min_x < other.min_x {
                self.min_x
            } else {
                other.min_x
            },
            min_y: if self.min_y < other.min_y {
                self.min_y
            } else {
                other.min_y
            },
            min_z: if self.min_z < other.min_z {
                self.min_z
            } else {
                other.min_z
            },
            max_x: if self.max_x > other.max_x {
                self.max_x
            } else {
                other.max_x
            },
            max_y: if self.max_y > other.max_y {
                self.max_y
            } else {
                other.max_y
            },
            max_z: if self.max_z > other.max_z {
                self.max_z
            } else {
                other.max_z
            },
        }
    }

    #[inline]
    pub const fn is_close_to_chunk(self, chunk: ChunkPos, radius: i32) -> bool {
        let min_x = (chunk.x << 4) - radius;
        let min_z = (chunk.z << 4) - radius;
        let max_x = (chunk.x << 4) + 15 + radius;
        let max_z = (chunk.z << 4) + 15 + radius;
        self.intersects_xz(min_x, min_z, max_x, max_z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Rotation {
    None = 0,
    Clockwise90 = 1,
    Clockwise180 = 2,
    CounterClockwise90 = 3,
}

impl Rotation {
    pub const ALL: [Self; 4] = [
        Self::None,
        Self::Clockwise90,
        Self::Clockwise180,
        Self::CounterClockwise90,
    ];

    #[inline]
    pub fn random(rng: &mut WorldgenRandom) -> Self {
        Self::ALL[rng.next_int_bound(4) as usize]
    }

    pub fn shuffled(rng: &mut WorldgenRandom) -> [Self; 4] {
        let mut arr = Self::ALL;
        for i in (1..arr.len()).rev() {
            let j = rng.next_int_bound((i + 1) as i32) as usize;
            arr.swap(i, j);
        }
        arr
    }

    #[inline]
    pub const fn clockwise(self) -> Self {
        match self {
            Self::None => Self::Clockwise90,
            Self::Clockwise90 => Self::Clockwise180,
            Self::Clockwise180 => Self::CounterClockwise90,
            Self::CounterClockwise90 => Self::None,
        }
    }

    #[inline]
    pub const fn counter_clockwise(self) -> Self {
        match self {
            Self::None => Self::CounterClockwise90,
            Self::Clockwise90 => Self::None,
            Self::Clockwise180 => Self::Clockwise90,
            Self::CounterClockwise90 => Self::Clockwise180,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mirror {
    None,
    LeftRight,
    FrontBack,
}

// ---------------------------------------------------------------------------
// Coordinate & BlockState Transform (MC StructureTemplate.transform)
// ---------------------------------------------------------------------------

#[inline]
pub const fn transform_relative_pos(
    pos: [i32; 3],
    mirror: Mirror,
    rotation: Rotation,
    pivot: [i32; 3],
) -> [i32; 3] {
    let mut x = pos[0];
    let y = pos[1];
    let mut z = pos[2];
    match mirror {
        Mirror::None => {}
        Mirror::LeftRight => z = -z,
        Mirror::FrontBack => x = -x,
    }
    let px = pivot[0];
    let pz = pivot[2];
    let (rx, rz) = match rotation {
        Rotation::None => (x, z),
        Rotation::Clockwise90 => (px + pz - z, pz - px + x),
        Rotation::Clockwise180 => (px + px - x, pz + pz - z),
        Rotation::CounterClockwise90 => (px - pz + z, pz + px - x),
    };
    [rx, y, rz]
}

#[inline]
pub fn transform_relative_vec3(
    vec: [f64; 3],
    mirror: Mirror,
    rotation: Rotation,
    pivot: [i32; 3],
) -> [f64; 3] {
    let mut x = vec[0];
    let y = vec[1];
    let mut z = vec[2];
    match mirror {
        Mirror::None => {}
        Mirror::LeftRight => z = 1.0 - z,
        Mirror::FrontBack => x = 1.0 - x,
    }
    let px = f64::from(pivot[0]);
    let pz = f64::from(pivot[2]);
    match rotation {
        Rotation::None => [x, y, z],
        Rotation::Clockwise90 => [px + pz + 1.0 - z, y, pz - px + x],
        Rotation::Clockwise180 => [px + px + 1.0 - x, y, pz + pz + 1.0 - z],
        Rotation::CounterClockwise90 => [px - pz + z, y, px + pz + 1.0 - x],
    }
}

#[inline]
fn rotate_dir_str(dir: &str, rot: Rotation) -> &str {
    match (dir, rot) {
        (_, Rotation::None) => dir,
        ("north", Rotation::Clockwise90) => "east",
        ("east", Rotation::Clockwise90) => "south",
        ("south", Rotation::Clockwise90) => "west",
        ("west", Rotation::Clockwise90) => "north",
        ("north", Rotation::Clockwise180) => "south",
        ("east", Rotation::Clockwise180) => "west",
        ("south", Rotation::Clockwise180) => "north",
        ("west", Rotation::Clockwise180) => "east",
        ("north", Rotation::CounterClockwise90) => "west",
        ("east", Rotation::CounterClockwise90) => "north",
        ("south", Rotation::CounterClockwise90) => "east",
        ("west", Rotation::CounterClockwise90) => "south",
        _ => dir,
    }
}

#[inline]
fn mirror_dir_str(dir: &str, mirror: Mirror) -> &str {
    match (dir, mirror) {
        (_, Mirror::None) => dir,
        ("north", Mirror::LeftRight) => "south",
        ("south", Mirror::LeftRight) => "north",
        ("east", Mirror::FrontBack) => "west",
        ("west", Mirror::FrontBack) => "east",
        _ => dir,
    }
}

#[inline]
fn transform_dir_str(dir: &str, rot: Rotation, mirror: Mirror) -> &str {
    rotate_dir_str(mirror_dir_str(dir, mirror), rot)
}

#[inline]
fn parse_orientation(orient: &str) -> (&str, &str) {
    orient.split_once('_').unwrap_or(("north", "up"))
}

fn format_orientation(front: &str, top: &str) -> Option<&'static str> {
    match (front, top) {
        ("down", "east") => Some("down_east"),
        ("down", "north") => Some("down_north"),
        ("down", "south") => Some("down_south"),
        ("down", "west") => Some("down_west"),
        ("up", "east") => Some("up_east"),
        ("up", "north") => Some("up_north"),
        ("up", "south") => Some("up_south"),
        ("up", "west") => Some("up_west"),
        ("west", "up") => Some("west_up"),
        ("east", "up") => Some("east_up"),
        ("north", "up") => Some("north_up"),
        ("south", "up") => Some("south_up"),
        _ => None,
    }
}

#[inline]
fn mirror_rail_shape_str(shape: &str, mirror: Mirror) -> &str {
    match (shape, mirror) {
        (_, Mirror::None) => shape,
        ("ascending_north", Mirror::LeftRight) => "ascending_south",
        ("ascending_south", Mirror::LeftRight) => "ascending_north",
        ("south_east", Mirror::LeftRight) => "north_east",
        ("south_west", Mirror::LeftRight) => "north_west",
        ("north_west", Mirror::LeftRight) => "south_west",
        ("north_east", Mirror::LeftRight) => "south_east",
        ("ascending_east", Mirror::FrontBack) => "ascending_west",
        ("ascending_west", Mirror::FrontBack) => "ascending_east",
        ("south_east", Mirror::FrontBack) => "south_west",
        ("south_west", Mirror::FrontBack) => "south_east",
        ("north_west", Mirror::FrontBack) => "north_east",
        ("north_east", Mirror::FrontBack) => "north_west",
        _ => shape,
    }
}

#[inline]
fn rotate_rail_shape_str(shape: &str, rot: Rotation) -> Option<&'static str> {
    match (shape, rot) {
        ("north_south", Rotation::None) => Some("north_south"),
        ("east_west", Rotation::None) => Some("east_west"),
        ("ascending_east", Rotation::None) => Some("ascending_east"),
        ("ascending_west", Rotation::None) => Some("ascending_west"),
        ("ascending_north", Rotation::None) => Some("ascending_north"),
        ("ascending_south", Rotation::None) => Some("ascending_south"),
        ("south_east", Rotation::None) => Some("south_east"),
        ("south_west", Rotation::None) => Some("south_west"),
        ("north_west", Rotation::None) => Some("north_west"),
        ("north_east", Rotation::None) => Some("north_east"),

        ("ascending_east", Rotation::Clockwise90) => Some("ascending_south"),
        ("ascending_west", Rotation::Clockwise90) => Some("ascending_north"),
        ("ascending_north", Rotation::Clockwise90) => Some("ascending_east"),
        ("ascending_south", Rotation::Clockwise90) => Some("ascending_west"),
        ("north_south", Rotation::Clockwise90) => Some("east_west"),
        ("east_west", Rotation::Clockwise90) => Some("north_south"),
        ("south_east", Rotation::Clockwise90) => Some("south_west"),
        ("south_west", Rotation::Clockwise90) => Some("north_west"),
        ("north_west", Rotation::Clockwise90) => Some("north_east"),
        ("north_east", Rotation::Clockwise90) => Some("south_east"),

        ("ascending_east", Rotation::Clockwise180) => Some("ascending_west"),
        ("ascending_west", Rotation::Clockwise180) => Some("ascending_east"),
        ("ascending_north", Rotation::Clockwise180) => Some("ascending_south"),
        ("ascending_south", Rotation::Clockwise180) => Some("ascending_north"),
        ("north_south", Rotation::Clockwise180) => Some("north_south"),
        ("east_west", Rotation::Clockwise180) => Some("east_west"),
        ("south_east", Rotation::Clockwise180) => Some("north_west"),
        ("south_west", Rotation::Clockwise180) => Some("north_east"),
        ("north_west", Rotation::Clockwise180) => Some("south_east"),
        ("north_east", Rotation::Clockwise180) => Some("south_west"),

        ("ascending_east", Rotation::CounterClockwise90) => Some("ascending_north"),
        ("ascending_west", Rotation::CounterClockwise90) => Some("ascending_south"),
        ("ascending_north", Rotation::CounterClockwise90) => Some("ascending_west"),
        ("ascending_south", Rotation::CounterClockwise90) => Some("ascending_east"),
        ("north_south", Rotation::CounterClockwise90) => Some("east_west"),
        ("east_west", Rotation::CounterClockwise90) => Some("north_south"),
        ("south_east", Rotation::CounterClockwise90) => Some("north_east"),
        ("south_west", Rotation::CounterClockwise90) => Some("south_east"),
        ("north_west", Rotation::CounterClockwise90) => Some("south_west"),
        ("north_east", Rotation::CounterClockwise90) => Some("north_west"),
        _ => None,
    }
}

pub fn rotate_state(
    mut state: VanillaBlockState,
    rot: Rotation,
    mirror: Mirror,
) -> VanillaBlockState {
    if rot == Rotation::None && mirror == Mirror::None {
        return state;
    }
    if let Some(shape) = blocks::get_property(state, "shape")
        && let Some(ns) = rotate_rail_shape_str(mirror_rail_shape_str(shape, mirror), rot)
        && ns != shape
        && let Some(next) = blocks::with_property(state, "shape", ns)
    {
        state = next;
    }
    if let Some(facing) = blocks::get_property(state, "facing") {
        let nf = transform_dir_str(facing, rot, mirror);
        if nf != facing
            && let Some(next) = blocks::with_property(state, "facing", nf)
        {
            state = next;
        }
    }
    if let Some(axis) = blocks::get_property(state, "axis")
        && matches!(rot, Rotation::Clockwise90 | Rotation::CounterClockwise90)
    {
        let na = match axis {
            "x" => "z",
            "z" => "x",
            other => other,
        };
        if na != axis
            && let Some(next) = blocks::with_property(state, "axis", na)
        {
            state = next;
        }
    }
    if let Some(orient) = blocks::get_property(state, "orientation") {
        let (f, t) = parse_orientation(orient);
        let nf = transform_dir_str(f, rot, mirror);
        let nt = transform_dir_str(t, rot, mirror);
        if let Some(combined) = format_orientation(nf, nt)
            && let Some(next) = blocks::with_property(state, "orientation", combined)
        {
            state = next;
        }
    }
    if let Some(r_str) = blocks::get_property(state, "rotation")
        && let Ok(r_val) = r_str.parse::<usize>()
    {
        let mirrored = match mirror {
            Mirror::None => r_val,
            Mirror::LeftRight => (16 - r_val) % 16,
            Mirror::FrontBack => (8 + 16 - r_val) % 16,
        };
        let rotated = (mirrored + (rot as usize) * 4) % 16;
        let buf = rotated.to_string();
        if let Some(next) = blocks::with_property(state, "rotation", &buf) {
            state = next;
        }
    }
    if matches!(
        rot,
        Rotation::Clockwise90 | Rotation::Clockwise180 | Rotation::CounterClockwise90
    ) || mirror != Mirror::None
    {
        let n = blocks::get_property(state, "north");
        let e = blocks::get_property(state, "east");
        let s = blocks::get_property(state, "south");
        let w = blocks::get_property(state, "west");
        if let (Some(nv), Some(ev), Some(sv), Some(wv)) = (n, e, s, w) {
            let (mn, me, ms, mw) = match mirror {
                Mirror::None => (nv, ev, sv, wv),
                Mirror::LeftRight => (sv, ev, nv, wv),
                Mirror::FrontBack => (nv, wv, sv, ev),
            };
            let (rn, re, rs, rw) = match rot {
                Rotation::None => (mn, me, ms, mw),
                Rotation::Clockwise90 => (mw, mn, me, ms),
                Rotation::Clockwise180 => (ms, mw, mn, me),
                Rotation::CounterClockwise90 => (me, ms, mw, mn),
            };
            if let Some(s1) = blocks::with_property(state, "north", rn)
                && let Some(s2) = blocks::with_property(s1, "east", re)
                && let Some(s3) = blocks::with_property(s2, "south", rs)
                && let Some(s4) = blocks::with_property(s3, "west", rw)
            {
                state = s4;
            }
        }
    }
    state
}

// ---------------------------------------------------------------------------
// Registry Lookups
// ---------------------------------------------------------------------------

#[inline]
pub fn str_by_idx(idx: u16) -> &'static str {
    STRING_TABLE.get(usize::from(idx)).copied().unwrap_or("")
}

pub fn structure_set_from_name(name: &str) -> Option<StructureSetId> {
    let key = if name.starts_with("minecraft:") {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    STRUCTURE_SET_NAMES
        .binary_search(&key.as_str())
        .ok()
        .map(|i| StructureSetId(i as u8))
}

pub fn structure_from_name(name: &str) -> Option<StructureId> {
    let key = if name.starts_with("minecraft:") {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    STRUCTURE_NAMES
        .binary_search(&key.as_str())
        .ok()
        .map(|i| StructureId(i as u8))
}

pub fn template_pool_from_name(name: &str) -> Option<TemplatePoolId> {
    let key = if name.starts_with("minecraft:") {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    TEMPLATE_POOL_NAMES
        .binary_search(&key.as_str())
        .ok()
        .map(|i| TemplatePoolId(i as u8))
}

pub fn processor_list_from_name(name: &str) -> Option<ProcessorListId> {
    let key = if name.starts_with("minecraft:") {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    PROCESSOR_LIST_NAMES
        .binary_search(&key.as_str())
        .ok()
        .map(|i| ProcessorListId(i as u8))
}

#[inline]
pub const fn structure_accepts_biome(st: &StaticStructure, biome: BiomeId) -> bool {
    let idx = biome.0;
    if idx < 64 {
        (st.biome_mask_lo & (1_u64 << idx)) != 0
    } else if idx < 128 {
        (st.biome_mask_hi & (1_u64 << (idx - 64))) != 0
    } else {
        false
    }
}

#[inline]
pub const fn preferred_biome_matches(lo: u64, hi: u64, biome: BiomeId) -> bool {
    let idx = biome.0;
    if idx < 64 {
        (lo & (1_u64 << idx)) != 0
    } else if idx < 128 {
        (hi & (1_u64 << (idx - 64))) != 0
    } else {
        false
    }
}

pub fn eval_height_provider(
    hp: StaticHeightProvider,
    rng: &mut WorldgenRandom,
    min_y: i32,
    gen_height: i32,
    sea_level: i32,
) -> i32 {
    match hp {
        StaticHeightProvider::Constant(anc) => anc.resolve_y(min_y, gen_height, sea_level),
        StaticHeightProvider::Uniform {
            min_inclusive,
            max_inclusive,
        } => {
            let lo = min_inclusive.resolve_y(min_y, gen_height, sea_level);
            let hi = max_inclusive.resolve_y(min_y, gen_height, sea_level);
            rng.next_int_between_inclusive(lo, hi)
        }
    }
}

// ---------------------------------------------------------------------------
// Template Decoding & Jigsaw Info
// ---------------------------------------------------------------------------

pub fn template_size(id: TemplateId, rot: Rotation) -> [i32; 3] {
    let Some(meta) = TEMPLATES.get(usize::from(id.0)) else {
        return [0, 0, 0];
    };
    let sx = i32::from(meta.size[0]);
    let sy = i32::from(meta.size[1]);
    let sz = i32::from(meta.size[2]);
    match rot {
        Rotation::None | Rotation::Clockwise180 => [sx, sy, sz],
        Rotation::Clockwise90 | Rotation::CounterClockwise90 => [sz, sy, sx],
    }
}

pub fn template_bounding_box(
    id: TemplateId,
    pos: [i32; 3],
    rot: Rotation,
    mirror: Mirror,
    pivot: [i32; 3],
) -> BoundingBox {
    let Some(meta) = TEMPLATES.get(usize::from(id.0)) else {
        return BoundingBox::new(pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]);
    };
    let sx = i32::from(meta.size[0]);
    let sy = i32::from(meta.size[1]);
    let sz = i32::from(meta.size[2]);
    if sx == 0 || sy == 0 || sz == 0 {
        return BoundingBox::new(pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]);
    }
    let corners = [
        transform_relative_pos([0, 0, 0], mirror, rot, pivot),
        transform_relative_pos([sx - 1, sy - 1, sz - 1], mirror, rot, pivot),
    ];
    let min_x = pos[0] + corners[0][0].min(corners[1][0]);
    let max_x = pos[0] + corners[0][0].max(corners[1][0]);
    let min_y = pos[1] + corners[0][1].min(corners[1][1]);
    let max_y = pos[1] + corners[0][1].max(corners[1][1]);
    let min_z = pos[2] + corners[0][2].min(corners[1][2]);
    let max_z = pos[2] + corners[0][2].max(corners[1][2]);
    BoundingBox::new(min_x, min_y, min_z, max_x, max_y, max_z)
}

/// Decodes RLE template cells into `(y * sz + z) * sx + x` order (`0` = empty/absent,
/// `1..=pal_len` = 1-based palette index).
pub fn decode_template_rle(slice: &TemplateShardSlice, out: &mut Vec<u8>) {
    let sx = usize::from(slice.entry.size[0]);
    let sy = usize::from(slice.entry.size[1]);
    let sz = usize::from(slice.entry.size[2]);
    let total = sx * sy * sz;
    out.clear();
    out.reserve(total);
    let data = slice.rle_data;
    let mut i = 0_usize;
    while i < data.len() && out.len() < total {
        let b = data[i];
        if (b & 0x80) != 0 {
            let run = usize::from(b & 0x7f) + 2;
            let val = data.get(i + 1).copied().unwrap_or(0);
            let take = run.min(total - out.len());
            out.resize(out.len() + take, val);
            i += 2;
        } else {
            out.push(b);
            i += 1;
        }
    }
    if out.len() < total {
        out.resize(total, 0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JigsawBlockInfo {
    pub pos: [i32; 3],
    pub state: VanillaBlockState,
    pub final_state: VanillaBlockState,
    pub pool_id: Option<TemplatePoolId>,
    pub pool_str_idx: u16,
    pub name_idx: u16,
    pub target_idx: u16,
    pub aligned_joint: bool,
    pub placement_priority: i16,
    pub selection_priority: i16,
}

impl JigsawBlockInfo {
    #[inline]
    pub fn front_and_top(&self) -> (&str, &str) {
        let orient = blocks::get_property(self.state, "orientation").unwrap_or("north_up");
        parse_orientation(orient)
    }

    #[inline]
    pub fn front_step(&self) -> [i32; 3] {
        match self.front_and_top().0 {
            "down" => [0, -1, 0],
            "up" => [0, 1, 0],
            "north" => [0, 0, -1],
            "south" => [0, 0, 1],
            "west" => [-1, 0, 0],
            "east" => [1, 0, 0],
            _ => [0, 0, -1],
        }
    }

    pub fn can_attach(&self, target: &Self) -> bool {
        let (sf, st) = self.front_and_top();
        let (tf, tt) = target.front_and_top();
        let opp = match sf {
            "down" => "up",
            "up" => "down",
            "north" => "south",
            "south" => "north",
            "west" => "east",
            "east" => "west",
            _ => "",
        };
        if tf != opp {
            return false;
        }
        if !self.aligned_joint || st == tt {
            self.target_idx == target.name_idx
        } else {
            false
        }
    }
}

pub fn template_jigsaws(
    id: TemplateId,
    pos: [i32; 3],
    rot: Rotation,
    rng: &mut WorldgenRandom,
) -> Vec<JigsawBlockInfo> {
    let Some(slice) = template_shard_data(id) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(slice.jigsaws.len());
    for j in slice.jigsaws {
        let rel = transform_relative_pos(
            [
                i32::from(j.pos[0]),
                i32::from(j.pos[1]),
                i32::from(j.pos[2]),
            ],
            Mirror::None,
            rot,
            [0, 0, 0],
        );
        let st = rotate_state(VanillaBlockState(u32::from(j.state)), rot, Mirror::None);
        let fst = rotate_state(
            VanillaBlockState(u32::from(j.final_state)),
            rot,
            Mirror::None,
        );
        let pid = if j.pool_id < TEMPLATE_POOL_COUNT as u16 {
            Some(TemplatePoolId(j.pool_id as u8))
        } else {
            None
        };
        out.push(JigsawBlockInfo {
            pos: [pos[0] + rel[0], pos[1] + rel[1], pos[2] + rel[2]],
            state: st,
            final_state: fst,
            pool_id: pid,
            pool_str_idx: j.pool_str_idx,
            name_idx: j.name_idx,
            target_idx: j.target_idx,
            aligned_joint: j.joint != 0,
            placement_priority: j.placement_priority,
            selection_priority: j.selection_priority,
        });
    }
    // Fisher-Yates shuffle, then stable-sort descending by selection_priority
    for i in (1..out.len()).rev() {
        let j = rng.next_int_bound((i + 1) as i32) as usize;
        out.swap(i, j);
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.selection_priority));
    out
}

// ---------------------------------------------------------------------------
// StructurePlacement & ConcentricRings (`StructureSet`)
// ---------------------------------------------------------------------------

#[inline]
pub fn set_large_feature_with_salt(seed: i64, x: i32, z: i32, salt: i32) -> LegacyRandomSource {
    let result = i64::from(x)
        .wrapping_mul(341_873_128_712)
        .wrapping_add(i64::from(z).wrapping_mul(132_897_987_541))
        .wrapping_add(seed)
        .wrapping_add(i64::from(salt));
    LegacyRandomSource::new(result)
}

pub fn random_spread_chunk(
    seed: i64,
    spacing: i32,
    separation: i32,
    spread_type: SpreadType,
    salt: i32,
    source_x: i32,
    source_z: i32,
) -> ChunkPos {
    let grid_x = source_x.div_euclid(spacing);
    let grid_z = source_z.div_euclid(spacing);
    let mut rng = set_large_feature_with_salt(seed, grid_x, grid_z, salt);
    let limit = (spacing - separation).max(1);
    let (sx, sz) = match spread_type {
        SpreadType::Linear => (
            rng.next_int_bound(limit).unwrap_or(0),
            rng.next_int_bound(limit).unwrap_or(0),
        ),
        SpreadType::Triangular => (
            (rng.next_int_bound(limit).unwrap_or(0) + rng.next_int_bound(limit).unwrap_or(0)) / 2,
            (rng.next_int_bound(limit).unwrap_or(0) + rng.next_int_bound(limit).unwrap_or(0)) / 2,
        ),
    };
    ChunkPos {
        x: grid_x * spacing + sx,
        z: grid_z * spacing + sz,
    }
}

pub fn check_frequency_reduction(
    method: FrequencyReduction,
    seed: i64,
    salt: i32,
    chunk_x: i32,
    chunk_z: i32,
    probability: f32,
) -> bool {
    if probability >= 1.0 {
        return true;
    }
    if probability <= 0.0 {
        return false;
    }
    match method {
        FrequencyReduction::Default => {
            let mut rng = set_large_feature_with_salt(seed, salt, chunk_x, chunk_z);
            rng.next_float() < probability
        }
        FrequencyReduction::LegacyType1 => {
            let cx = chunk_x >> 4;
            let cz = chunk_z >> 4;
            let mut rng = LegacyRandomSource::new(i64::from(cx ^ (cz << 4)) ^ seed);
            let _ = rng.next_int();
            let bound = (1.0 / probability) as i32;
            bound <= 0 || rng.next_int_bound(bound).unwrap_or(1) == 0
        }
        FrequencyReduction::LegacyType2 => {
            let mut rng = set_large_feature_with_salt(seed, chunk_x, chunk_z, 10_387_320);
            rng.next_float() < probability
        }
        FrequencyReduction::LegacyType3 => {
            let mut rng = large_feature_seed(seed, chunk_x, chunk_z);
            rng.next_double() < f64::from(probability)
        }
    }
}

/// Computes all 128 Stronghold ring positions deterministically for `seed`, matching
/// `ChunkGeneratorStructureState.generateRingPositions`.
pub fn generate_concentric_ring_positions(
    seed: i64,
    distance: i32,
    spread_init: i32,
    count: i32,
    preferred_biomes_lo: u64,
    preferred_biomes_hi: u64,
    biome_source: Option<(&VanillaBiomeSource, &VanillaNoiseRouter)>,
) -> Vec<ChunkPos> {
    if count <= 0 {
        return Vec::new();
    }
    let mut rng = LegacyRandomSource::new(seed);
    let mut angle = rng.next_double() * std::f64::consts::TAU;
    let mut spread = spread_init.max(1);
    let mut pos_in_circle = 0;
    let mut circle = 0;
    let mut out = Vec::with_capacity(count as usize);
    let mut ctx = SamplerContext::cached();

    for i in 0..count {
        let dist = f64::from(4 * distance + distance * circle * 6)
            + (rng.next_double() - 0.5) * f64::from(distance) * 2.5;
        let init_x = (angle.cos() * dist).round() as i32;
        let init_z = (angle.sin() * dist).round() as i32;
        let biome_seed = rng.next_long();

        let chosen = if let Some((bsrc, router)) = biome_source {
            let mut search_rng = LegacyRandomSource::new(biome_seed);
            let center_bx = (init_x << 4) + 8;
            let center_bz = (init_z << 4) + 8;
            let mut found: Option<ChunkPos> = None;
            let mut match_count = 0_i32;
            // Quart square scan over +-112 blocks at quartY=0, step=1 (BiomeSource.findBiomeHorizontal)
            let q_radius = 112 >> 2;
            let q_cx = center_bx >> 2;
            let q_cz = center_bz >> 2;
            for dz in -q_radius..=q_radius {
                for dx in -q_radius..=q_radius {
                    let qx = q_cx + dx;
                    let qz = q_cz + dz;
                    let biome = bsrc.biome_at_quart(router, &mut ctx, qx, 0, qz);
                    if preferred_biome_matches(preferred_biomes_lo, preferred_biomes_hi, biome) {
                        if found.is_none()
                            || search_rng.next_int_bound(match_count + 1).unwrap_or(0) == 0
                        {
                            found = Some(ChunkPos {
                                x: qx >> 2,
                                z: qz >> 2,
                            });
                        }
                        match_count += 1;
                    }
                }
            }
            found.unwrap_or(ChunkPos {
                x: init_x,
                z: init_z,
            })
        } else {
            ChunkPos {
                x: init_x,
                z: init_z,
            }
        };
        out.push(chosen);

        angle += std::f64::consts::TAU / f64::from(spread);
        pos_in_circle += 1;
        if pos_in_circle == spread {
            circle += 1;
            pos_in_circle = 0;
            spread += 2 * spread / (circle + 1);
            spread = spread.min((count - i).max(1));
            angle += rng.next_double() * std::f64::consts::TAU;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// ProcessorList Execution (all 4 MC 26.3 processor types)
// ---------------------------------------------------------------------------

#[inline]
fn mth_get_seed(x: i32, y: i32, z: i32) -> i64 {
    let l = i64::from(x.wrapping_mul(3_129_871))
        ^ (i64::from(z).wrapping_mul(116_129_781))
        ^ i64::from(y);
    let l = l
        .wrapping_mul(l)
        .wrapping_mul(42_317_861)
        .wrapping_add(l.wrapping_mul(11));
    l >> 16
}

fn tag_contains_state(start: u16, len: u16, state: VanillaBlockState) -> bool {
    let Some(bid) = blocks::state_to_block(state) else {
        return false;
    };
    let slice = &TAG_BLOCK_IDS[usize::from(start)..usize::from(start + len)];
    slice.binary_search(&bid.0).is_ok()
}

fn eval_rule_input(
    pred: StaticRulePred,
    state: VanillaBlockState,
    rng: &mut LegacyRandomSource,
) -> bool {
    match pred {
        StaticRulePred::AlwaysTrue => true,
        StaticRulePred::BlockMatch(bid) => blocks::state_to_block(state) == Some(BlockId(bid)),
        StaticRulePred::BlockStateMatch(sid) => state.0 == u32::from(sid),
        StaticRulePred::RandomBlockMatch {
            block_id,
            probability_bits,
        } => {
            blocks::state_to_block(state) == Some(BlockId(block_id))
                && rng.next_float() < f32::from_bits(probability_bits)
        }
        StaticRulePred::TagMatch { start, len } => tag_contains_state(start, len, state),
    }
}

fn eval_rule_loc(pred: StaticLocPred, existing_world_state: VanillaBlockState) -> bool {
    match pred {
        StaticLocPred::AlwaysTrue => true,
        StaticLocPred::BlockMatch(bid) => {
            blocks::state_to_block(existing_world_state) == Some(BlockId(bid))
        }
    }
}

fn eval_rule_pos(
    pred: StaticPosPred,
    world_pos: [i32; 3],
    ref_pos: [i32; 3],
    rng: &mut LegacyRandomSource,
) -> bool {
    match pred {
        StaticPosPred::AlwaysTrue => true,
        StaticPosPred::AxisAlignedLinear {
            min_chance_bits,
            max_chance_bits,
            min_dist,
            max_dist,
            axis,
        } => {
            let dist = match axis {
                0 => (world_pos[0] - ref_pos[0]).abs(),
                1 => (world_pos[1] - ref_pos[1]).abs(),
                _ => (world_pos[2] - ref_pos[2]).abs(),
            };
            let t = if max_dist == min_dist {
                0.0
            } else {
                ((dist - min_dist) as f32 / (max_dist - min_dist) as f32).clamp(0.0, 1.0)
            };
            let min_c = f32::from_bits(min_chance_bits);
            let max_c = f32::from_bits(max_chance_bits);
            let chance = min_c + t * (max_c - min_c);
            rng.next_float() <= chance
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProcessedCell {
    pub pos: [i32; 3],
    pub state: VanillaBlockState,
    pub loot_table: Option<&'static str>,
}

pub fn apply_processor_list(
    list_id: ProcessorListId,
    seed: i64,
    ref_pos: [i32; 3],
    cells: &mut Vec<ProcessedCell>,
    world_get: impl Fn(i32, i32, i32) -> VanillaBlockState,
) {
    let Some(pl) = PROCESSOR_LISTS.get(usize::from(list_id.0)) else {
        return;
    };
    let procs = &PROCESSORS[usize::from(pl.start)..usize::from(pl.start + pl.len)];
    for &proc_item in procs {
        match proc_item {
            StaticProcessor::BlockRot {
                integrity_bits,
                tag_start,
                tag_len,
            } => {
                let integrity = f32::from_bits(integrity_bits);
                cells.retain(|cell| {
                    let eligible =
                        tag_len == 0 || tag_contains_state(tag_start, tag_len, cell.state);
                    if !eligible {
                        return true;
                    }
                    let mut rng = LegacyRandomSource::new(
                        mth_get_seed(cell.pos[0], cell.pos[1], cell.pos[2]) ^ seed,
                    );
                    rng.next_float() <= integrity
                });
            }
            StaticProcessor::ProtectedBlocks { tag_start, tag_len } => {
                cells.retain(|cell| {
                    let existing = world_get(cell.pos[0], cell.pos[1], cell.pos[2]);
                    !tag_contains_state(tag_start, tag_len, existing)
                });
            }
            StaticProcessor::Rule { start, len } => {
                let rules = &PROCESSOR_RULES[usize::from(start)..usize::from(start + len)];
                for cell in cells.iter_mut() {
                    let mut rng = LegacyRandomSource::new(mth_get_seed(
                        cell.pos[0],
                        cell.pos[1],
                        cell.pos[2],
                    ));
                    let existing = world_get(cell.pos[0], cell.pos[1], cell.pos[2]);
                    for rule in rules {
                        if eval_rule_input(rule.input, cell.state, &mut rng)
                            && eval_rule_loc(rule.location, existing)
                            && eval_rule_pos(rule.position, cell.pos, ref_pos, &mut rng)
                        {
                            cell.state = VanillaBlockState(u32::from(rule.output_state));
                            if rule.append_loot_idx != 0 {
                                cell.loot_table = Some(str_by_idx(rule.append_loot_idx));
                            }
                            break;
                        }
                    }
                }
            }
            StaticProcessor::CappedRule { limit, start, len } => {
                if cells.is_empty() {
                    continue;
                }
                let mut cap_rng = LegacyRandomSource::new(
                    seed ^ mth_get_seed(ref_pos[0], ref_pos[1], ref_pos[2]),
                );
                let lim = match limit {
                    StaticIntRange::Constant(v) => v,
                    StaticIntRange::Uniform { min, max } => {
                        if max <= min {
                            min
                        } else {
                            min + cap_rng.next_int_bound(max - min + 1).unwrap_or(0)
                        }
                    }
                }
                .clamp(0, cells.len() as i32) as usize;
                if lim == 0 {
                    continue;
                }
                let mut indices: Vec<usize> = (0..cells.len()).collect();
                for i in (1..indices.len()).rev() {
                    let j = cap_rng.next_int_bound((i + 1) as i32).unwrap_or(0) as usize;
                    indices.swap(i, j);
                }
                let rules = &PROCESSOR_RULES[usize::from(start)..usize::from(start + len)];
                let mut replaced = 0_usize;
                for idx in indices {
                    if replaced >= lim {
                        break;
                    }
                    let cell = &mut cells[idx];
                    let mut rng = LegacyRandomSource::new(mth_get_seed(
                        cell.pos[0],
                        cell.pos[1],
                        cell.pos[2],
                    ));
                    let existing = world_get(cell.pos[0], cell.pos[1], cell.pos[2]);
                    for rule in rules {
                        if eval_rule_input(rule.input, cell.state, &mut rng)
                            && eval_rule_loc(rule.location, existing)
                            && eval_rule_pos(rule.position, cell.pos, ref_pos, &mut rng)
                        {
                            let new_state = VanillaBlockState(u32::from(rule.output_state));
                            let new_loot = if rule.append_loot_idx != 0 {
                                Some(str_by_idx(rule.append_loot_idx))
                            } else {
                                cell.loot_table
                            };
                            if new_state != cell.state || new_loot != cell.loot_table {
                                cell.state = new_state;
                                cell.loot_table = new_loot;
                                replaced += 1;
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// StructurePiece, StructureStart, and Beardifier (`DensityFieldHook`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JigsawJunction {
    pub source_x: i32,
    pub source_ground_y: i32,
    pub source_z: i32,
    pub delta_y: i32,
    pub dest_projection: Projection,
}

#[derive(Debug, Clone)]
pub enum StructurePiece {
    Template {
        template_id: TemplateId,
        pos: [i32; 3],
        rotation: Rotation,
        mirror: Mirror,
        pivot: [i32; 3],
        processor_list: ProcessorListId,
        legacy: bool,
        liquid_settings: LiquidSettings,
        palette_index: usize,
        ground_level_delta: i32,
        projection: Projection,
        bounding_box: BoundingBox,
        junctions: Vec<JigsawJunction>,
        ruined_portal_props: Option<RuinedPortalProps>,
    },
    Feature {
        feature_id: PlacedFeatureId,
        pos: [i32; 3],
        bounding_box: BoundingBox,
        projection: Projection,
        ground_level_delta: i32,
    },
    Procedural {
        bounding_box: BoundingBox,
        kind: ProceduralPieceKind,
        rotation: Rotation,
        ground_level_delta: i32,
    },
}

impl StructurePiece {
    #[inline]
    pub const fn bounding_box(&self) -> BoundingBox {
        match self {
            Self::Template { bounding_box, .. }
            | Self::Feature { bounding_box, .. }
            | Self::Procedural { bounding_box, .. } => *bounding_box,
        }
    }

    #[inline]
    pub const fn projection(&self) -> Projection {
        match self {
            Self::Template { projection, .. } | Self::Feature { projection, .. } => *projection,
            Self::Procedural { .. } => Projection::Rigid,
        }
    }

    #[inline]
    pub const fn ground_level_delta(&self) -> i32 {
        match self {
            Self::Template {
                ground_level_delta, ..
            }
            | Self::Feature {
                ground_level_delta, ..
            }
            | Self::Procedural {
                ground_level_delta, ..
            } => *ground_level_delta,
        }
    }

    pub fn move_by(&mut self, dx: i32, dy: i32, dz: i32) {
        match self {
            Self::Template {
                pos,
                bounding_box,
                junctions,
                ..
            } => {
                pos[0] += dx;
                pos[1] += dy;
                pos[2] += dz;
                *bounding_box = bounding_box.moved(dx, dy, dz);
                for j in junctions {
                    j.source_x += dx;
                    j.source_ground_y += dy;
                    j.source_z += dz;
                }
            }
            Self::Feature {
                pos, bounding_box, ..
            } => {
                pos[0] += dx;
                pos[1] += dy;
                pos[2] += dz;
                *bounding_box = bounding_box.moved(dx, dy, dz);
            }
            Self::Procedural { bounding_box, .. } => {
                *bounding_box = bounding_box.moved(dx, dy, dz);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct StructureStart {
    pub structure_id: StructureId,
    pub chunk_pos: ChunkPos,
    pub terrain_adaptation: TerrainAdaptation,
    pub step: GenerationStep,
    pub bounding_box: BoundingBox,
    pub pieces: Vec<StructurePiece>,
}

impl StructureStart {
    pub fn is_valid(&self) -> bool {
        !self.pieces.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeardRigid {
    pub box_bb: BoundingBox,
    pub adaptation: TerrainAdaptation,
    pub ground_level_delta: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Beardifier {
    pieces: Vec<BeardRigid>,
    junctions: Vec<JigsawJunction>,
    affected_box: Option<BoundingBox>,
}

fn beard_kernel() -> &'static [f32; 13_824] {
    static KERNEL: OnceLock<Box<[f32; 13_824]>> = OnceLock::new();
    KERNEL.get_or_init(|| {
        let mut buf = vec![0.0_f32; 13_824].into_boxed_slice();
        for zi in 0..24_i32 {
            for xi in 0..24_i32 {
                for yi in 0..24_i32 {
                    let dx = f64::from(xi - 12);
                    let dy = f64::from(yi - 12) + 0.5;
                    let dz = f64::from(zi - 12);
                    let d2 = dx * dx + dy * dy + dz * dz;
                    let idx = ((zi * 24 + xi) * 24 + yi) as usize;
                    buf[idx] = (-d2 / 16.0).exp() as f32;
                }
            }
        }
        match buf.try_into() {
            Ok(arr) => arr,
            Err(_) => Box::new([0.0_f32; 13_824]),
        }
    })
}

#[inline]
fn get_bury_contribution(dx: f32, dy: f32, dz: f32) -> f32 {
    let d2 = dx * dx + dy * dy + dz * dz;
    if d2 >= 36.0 {
        0.0
    } else {
        1.0 - d2.sqrt() / 6.0
    }
}

#[inline]
fn fast_inv_sqrt(x: f64) -> f64 {
    let xhalf = 0.5 * x;
    let i = 6_910_469_410_427_058_090_i64 - ((x.to_bits() as i64) >> 1);
    let y = f64::from_bits(i as u64);
    y * (1.5 - xhalf * y * y)
}

#[inline]
fn get_beard_contribution(dx: i32, dy: i32, dz: i32, y_to_ground: i32) -> f32 {
    let xi = dx + 12;
    let yi = dy + 12;
    let zi = dz + 12;
    if !(0..24).contains(&xi) || !(0..24).contains(&yi) || !(0..24).contains(&zi) {
        return 0.0;
    }
    let dy_off = (y_to_ground as f32) + 0.5;
    let d2 = (dx as f32) * (dx as f32) + dy_off * dy_off + (dz as f32) * (dz as f32);
    let inv_sqrt = fast_inv_sqrt(f64::from(d2 / 2.0)) as f32;
    let val = -dy_off * inv_sqrt / 2.0;
    let k = beard_kernel()[((zi * 24 + xi) * 24 + yi) as usize];
    val * k
}

impl Beardifier {
    pub const EMPTY: Self = Self {
        pieces: Vec::new(),
        junctions: Vec::new(),
        affected_box: None,
    };

    pub fn for_chunk(chunk: ChunkPos, starts: &[StructureStart]) -> Self {
        if starts.is_empty() {
            return Self::EMPTY;
        }
        let min_bx = chunk.x << 4;
        let min_bz = chunk.z << 4;
        let mut rigids = Vec::new();
        let mut junctions = Vec::new();
        let mut any_bb: Option<BoundingBox> = None;

        for start in starts {
            if start.terrain_adaptation == TerrainAdaptation::None {
                continue;
            }
            for piece in &start.pieces {
                let pbb = piece.bounding_box();
                if !pbb.is_close_to_chunk(chunk, 12) {
                    continue;
                }
                if piece.projection() == Projection::Rigid {
                    rigids.push(BeardRigid {
                        box_bb: pbb,
                        adaptation: start.terrain_adaptation,
                        ground_level_delta: piece.ground_level_delta(),
                    });
                    any_bb = Some(match any_bb {
                        None => pbb,
                        Some(cur) => cur.encapsulating(pbb),
                    });
                }
                if let StructurePiece::Template {
                    junctions: p_junc, ..
                } = piece
                {
                    for &j in p_junc {
                        if j.source_x > min_bx - 12
                            && j.source_z > min_bz - 12
                            && j.source_x < min_bx + 27
                            && j.source_z < min_bz + 27
                        {
                            junctions.push(j);
                            let jbb = BoundingBox::new(
                                j.source_x,
                                j.source_ground_y,
                                j.source_z,
                                j.source_x,
                                j.source_ground_y,
                                j.source_z,
                            );
                            any_bb = Some(match any_bb {
                                None => jbb,
                                Some(cur) => cur.encapsulating(jbb),
                            });
                        }
                    }
                }
            }
        }

        match any_bb {
            None => Self::EMPTY,
            Some(bb) => Self {
                pieces: rigids,
                junctions,
                affected_box: Some(bb.inflated_by(24)),
            },
        }
    }

    pub fn sample(&self, bx: i32, by: i32, bz: i32) -> f32 {
        let Some(aff) = self.affected_box else {
            return 0.0;
        };
        if !aff.contains(bx, by, bz) {
            return 0.0;
        }
        let mut val = 0.0_f32;
        for rigid in &self.pieces {
            let b = rigid.box_bb;
            let dx = (b.min_x - bx).max(bx - b.max_x).max(0);
            let dz = (b.min_z - bz).max(bz - b.max_z).max(0);
            let ground_y = b.min_y + rigid.ground_level_delta;
            let dy_to_ground = by - ground_y;
            let dy = match rigid.adaptation {
                TerrainAdaptation::None => 0,
                TerrainAdaptation::Bury | TerrainAdaptation::BeardThin => dy_to_ground,
                TerrainAdaptation::BeardBox => (ground_y - by).max(by - b.max_y).max(0),
                TerrainAdaptation::Encapsulate => (b.min_y - by).max(by - b.max_y).max(0),
            };
            val += match rigid.adaptation {
                TerrainAdaptation::None => 0.0,
                TerrainAdaptation::Bury => {
                    get_bury_contribution(dx as f32, (dy as f32) * 0.5, dz as f32)
                }
                TerrainAdaptation::BeardThin | TerrainAdaptation::BeardBox => {
                    get_beard_contribution(dx, dy, dz, dy_to_ground) * 0.8
                }
                TerrainAdaptation::Encapsulate => {
                    get_bury_contribution((dx as f32) * 0.5, (dy as f32) * 0.5, (dz as f32) * 0.5)
                        * 0.8
                }
            };
        }
        for j in &self.junctions {
            let dx = bx - j.source_x;
            let dy = by - j.source_ground_y;
            let dz = bz - j.source_z;
            val += get_beard_contribution(dx, dy, dz, dy) * 0.4;
        }
        val
    }
}

impl DensityFieldHook for Beardifier {
    #[inline]
    fn beardifier(&self, x: i32, y: i32, z: i32) -> f32 {
        self.sample(x, y, z)
    }
}

// ---------------------------------------------------------------------------
// JigsawPlacement Assembler (`JigsawPlacement.java`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct PoolAliasLookup {
    map: HashMap<u16, TemplatePoolId>,
}

impl PoolAliasLookup {
    pub fn from_config(cfg: &StaticJigsawConfig, seed: i64, start_pos: [i32; 3]) -> Self {
        let mut map = HashMap::new();
        if cfg.alias_len == 0 {
            return Self { map };
        }
        let mut rng =
            LegacyRandomSource::new(seed ^ mth_get_seed(start_pos[0], start_pos[1], start_pos[2]));
        let aliases = &POOL_ALIASES
            [usize::from(cfg.alias_start)..usize::from(cfg.alias_start + cfg.alias_len)];
        for &pa in aliases {
            match pa {
                StaticPoolAlias::Direct {
                    alias_str_idx,
                    target,
                } => {
                    map.insert(alias_str_idx, TemplatePoolId(target));
                }
                StaticPoolAlias::Random {
                    alias_str_idx,
                    start,
                    len,
                } => {
                    let targets = &data_registries::POOL_ALIAS_RANDOM_TARGETS
                        [usize::from(start)..usize::from(start + len)];
                    let total: u32 = targets.iter().map(|t| t.1).sum();
                    if total > 0 {
                        let mut pick = rng.next_int_bound(total as i32).unwrap_or(0) as u32;
                        for &(tid, w) in targets {
                            if pick < w {
                                map.insert(alias_str_idx, TemplatePoolId(tid));
                                break;
                            }
                            pick -= w;
                        }
                    }
                }
                StaticPoolAlias::RandomGroup { start, len } => {
                    let entries = &data_registries::POOL_ALIAS_GROUP_ENTRIES
                        [usize::from(start)..usize::from(start + len)];
                    // Collect distinct groups by group_tag
                    let mut groups: Vec<(u64, u32)> = Vec::new();
                    for &e in entries {
                        if !groups.iter().any(|g| g.0 == e.group_tag) {
                            groups.push((e.group_tag, e.weight));
                        }
                    }
                    let total: u32 = groups.iter().map(|g| g.1).sum();
                    if total > 0 {
                        let mut pick = rng.next_int_bound(total as i32).unwrap_or(0) as u32;
                        let mut chosen_tag = groups[0].0;
                        for &(gtag, w) in &groups {
                            if pick < w {
                                chosen_tag = gtag;
                                break;
                            }
                            pick -= w;
                        }
                        for &e in entries {
                            if e.group_tag == chosen_tag {
                                map.insert(e.alias_str_idx, TemplatePoolId(e.target));
                            }
                        }
                    }
                }
            }
        }
        Self { map }
    }

    pub fn lookup(&self, pool_id: Option<TemplatePoolId>, pool_str_idx: u16) -> TemplatePoolId {
        if let Some(&mapped) = self.map.get(&pool_str_idx) {
            return mapped;
        }
        if let Some(pid) = pool_id {
            // Check if pid's name is also overridden
            if let Some(p) = TEMPLATE_POOLS.get(usize::from(pid.0))
                && let Some(idx) = STRING_TABLE.iter().position(|&s| s == p.name)
                && let Some(&mapped) = self.map.get(&(idx as u16))
            {
                return mapped;
            }
            return pid;
        }
        TemplatePoolId(124) // minecraft:empty
    }
}

fn pool_elements(pool_id: TemplatePoolId) -> &'static [StaticPoolElement] {
    let Some(pool) = TEMPLATE_POOLS.get(usize::from(pool_id.0)) else {
        return &[];
    };
    &POOL_ELEMENTS[usize::from(pool.elem_start)..usize::from(pool.elem_start + pool.elem_len)]
}

fn shuffled_pool_elements(
    pool_id: TemplatePoolId,
    rng: &mut WorldgenRandom,
) -> Vec<StaticPoolElement> {
    let elems = pool_elements(pool_id);
    if elems.is_empty() {
        return Vec::new();
    }
    let mut expanded: Vec<StaticPoolElement> = Vec::new();
    for &e in elems {
        let rep = e.weight.min(150) as usize;
        for _ in 0..rep {
            expanded.push(e);
        }
    }
    for i in (1..expanded.len()).rev() {
        let j = rng.next_int_bound((i + 1) as i32) as usize;
        expanded.swap(i, j);
    }
    expanded
}

fn random_pool_element(
    pool_id: TemplatePoolId,
    rng: &mut WorldgenRandom,
) -> Option<StaticPoolElement> {
    let elems = pool_elements(pool_id);
    let total: u32 = elems.iter().map(|e| e.weight).sum();
    if total == 0 {
        return None;
    }
    let mut pick = rng.next_int_bound(total as i32) as u32;
    for &e in elems {
        if pick < e.weight {
            return Some(e);
        }
        pick -= e.weight;
    }
    elems.last().copied()
}

fn element_as_single(
    el: StaticPoolElement,
) -> Option<(TemplateId, ProcessorListId, bool, Option<LiquidSettings>)> {
    match el.kind {
        StaticPoolElementKind::Single {
            template_id,
            processor_list_id,
            legacy,
            override_liquid,
        } => {
            if usize::from(template_id) >= TEMPLATE_COUNT {
                None
            } else {
                Some((
                    TemplateId(template_id),
                    ProcessorListId(processor_list_id),
                    legacy,
                    override_liquid,
                ))
            }
        }
        StaticPoolElementKind::List { start, len } => {
            let subs =
                &data_registries::LIST_SUB_ELEMENTS[usize::from(start)..usize::from(start + len)];
            subs.first().and_then(|&s| element_as_single(s))
        }
        _ => None,
    }
}

fn pool_max_size(pool_id: TemplatePoolId) -> i32 {
    let mut max_s = 0;
    for &e in pool_elements(pool_id) {
        if let Some((tid, _, _, _)) = element_as_single(e)
            && let Some(meta) = TEMPLATES.get(usize::from(tid.0))
        {
            max_s = max_s.max(i32::from(meta.size[1]));
        }
    }
    max_s
}

#[derive(Debug, Clone)]
struct PendingJigsawNode {
    priority: i16,
    seq: usize,
    piece_idx: usize,
    depth: u8,
    free_idx: usize,
}

#[inline]
fn jigsaw_deflated_collides(
    tgt: BoundingBox,
    bounds: BoundingBox,
    occupied: &[BoundingBox],
) -> bool {
    let min_x = f64::from(tgt.min_x) + 0.25;
    let min_y = f64::from(tgt.min_y) + 0.25;
    let min_z = f64::from(tgt.min_z) + 0.25;
    let max_x = f64::from(tgt.max_x + 1) - 0.25;
    let max_y = f64::from(tgt.max_y + 1) - 0.25;
    let max_z = f64::from(tgt.max_z + 1) - 0.25;

    if min_x < f64::from(bounds.min_x)
        || max_x > f64::from(bounds.max_x + 1)
        || min_y < f64::from(bounds.min_y)
        || max_y > f64::from(bounds.max_y + 1)
        || min_z < f64::from(bounds.min_z)
        || max_z > f64::from(bounds.max_z + 1)
    {
        return true;
    }

    occupied.iter().any(|ob| {
        min_x < f64::from(ob.max_x + 1)
            && max_x > f64::from(ob.min_x)
            && min_y < f64::from(ob.max_y + 1)
            && max_y > f64::from(ob.min_y)
            && min_z < f64::from(ob.max_z + 1)
            && max_z > f64::from(ob.min_z)
    })
}

impl PartialEq for PendingJigsawNode {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}
impl Eq for PendingJigsawNode {}
impl PartialOrd for PendingJigsawNode {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for PendingJigsawNode {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.priority
            .cmp(&other.priority)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn assemble_jigsaw_structure(
    cfg: &StaticJigsawConfig,
    world_seed: i64,
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    min_y: i32,
    gen_height: i32,
    sea_level: i32,
    mut height_fn: impl FnMut(i32, i32, HeightmapType) -> i32,
) -> Option<Vec<StructurePiece>> {
    let start_h = eval_height_provider(cfg.start_height, rng, min_y, gen_height, sea_level);
    let start_pos = [chunk_pos.x << 4, start_h, chunk_pos.z << 4];
    let aliases = PoolAliasLookup::from_config(cfg, world_seed, start_pos);

    let empty_pool_id = template_pool_from_name("minecraft:empty").unwrap_or(TemplatePoolId(0));
    let start_pool = aliases.lookup(Some(TemplatePoolId(cfg.start_pool)), 0);
    let center_el = random_pool_element(start_pool, rng)?;
    let (center_tid, center_proc, center_legacy, center_oliq) = element_as_single(center_el)?;
    let center_rot = Rotation::random(rng);

    let anchored_pos = if cfg.has_start_jigsaw {
        let jigs = template_jigsaws(center_tid, start_pos, center_rot, rng);
        jigs.into_iter()
            .find(|j| j.name_idx == cfg.start_jigsaw_idx)
            .map(|j| j.pos)?
    } else {
        start_pos
    };
    let local_anchor = [
        anchored_pos[0] - start_pos[0],
        anchored_pos[1] - start_pos[1],
        anchored_pos[2] - start_pos[2],
    ];
    let adjusted_pos = [
        start_pos[0] - local_anchor[0],
        start_pos[1] - local_anchor[1],
        start_pos[2] - local_anchor[2],
    ];

    let mut center_bb = template_bounding_box(
        center_tid,
        adjusted_pos,
        center_rot,
        Mirror::None,
        [0, 0, 0],
    );
    let center_x = (center_bb.max_x + center_bb.min_x) / 2;
    let center_z = (center_bb.max_z + center_bb.min_z) / 2;
    let bottom_y = if let Some(hm) = cfg.project_to_heightmap {
        start_pos[1] + height_fn(center_x, center_z, hm)
    } else {
        adjusted_pos[1]
    };
    let old_ground_y = center_bb.min_y;
    let dy_start = bottom_y - old_ground_y;
    center_bb = center_bb.moved(0, dy_start, 0);
    let final_center_pos = [adjusted_pos[0], adjusted_pos[1] + dy_start, adjusted_pos[2]];

    if cfg.dimension_padding > 0 {
        let max_y = min_y + gen_height - 1;
        if center_bb.min_y < min_y + cfg.dimension_padding
            || center_bb.max_y > max_y - cfg.dimension_padding
        {
            return None;
        }
    }

    let center_y = bottom_y + local_anchor[1];
    let outer_bounds = BoundingBox::new(
        center_x - cfg.max_dist_h,
        (center_y - cfg.max_dist_v).max(min_y + cfg.dimension_padding),
        center_z - cfg.max_dist_h,
        center_x + cfg.max_dist_h,
        (center_y + cfg.max_dist_v).min(min_y + gen_height - 1 - cfg.dimension_padding),
        center_z + cfg.max_dist_h,
    );

    let mut pieces = vec![StructurePiece::Template {
        template_id: center_tid,
        pos: final_center_pos,
        rotation: center_rot,
        mirror: Mirror::None,
        pivot: [0, 0, 0],
        processor_list: center_proc,
        legacy: center_legacy,
        liquid_settings: center_oliq.unwrap_or(cfg.liquid_settings),
        palette_index: 0,
        ground_level_delta: 0,
        projection: center_el.projection,
        bounding_box: center_bb,
        junctions: Vec::new(),
        ruined_portal_props: None,
    }];

    if cfg.size == 0 {
        return Some(pieces);
    }

    let mut free_regions: Vec<(BoundingBox, Vec<BoundingBox>)> =
        vec![(outer_bounds, vec![center_bb])];
    let mut queue: BinaryHeap<PendingJigsawNode> = BinaryHeap::new();
    let mut seq = 0_usize;
    queue.push(PendingJigsawNode {
        priority: 0,
        seq,
        piece_idx: 0,
        depth: 0,
        free_idx: 0,
    });

    while let Some(node) = queue.pop() {
        let (src_tid, src_pos, src_rot, src_bb, src_proj, src_gld) = match &pieces[node.piece_idx] {
            StructurePiece::Template {
                template_id,
                pos,
                rotation,
                bounding_box,
                projection,
                ground_level_delta,
                ..
            } => (
                *template_id,
                *pos,
                *rotation,
                *bounding_box,
                *projection,
                *ground_level_delta,
            ),
            _ => continue,
        };
        let src_rigid = src_proj == Projection::Rigid;
        let mut source_free_idx: Option<usize> = None;
        let src_jigsaws = template_jigsaws(src_tid, src_pos, src_rot, rng);
        for src_j in src_jigsaws {
            let step = src_j.front_step();
            let tgt_jigsaw_pos = [
                src_j.pos[0] + step[0],
                src_j.pos[1] + step[1],
                src_j.pos[2] + step[2],
            ];
            let src_j_local_y = src_j.pos[1] - src_bb.min_y;
            let mut src_j_base_h: Option<i32> = None;

            let target_pool = aliases.lookup(src_j.pool_id, src_j.pool_str_idx);
            let Some(tp_meta) = TEMPLATE_POOLS.get(usize::from(target_pool.0)) else {
                continue;
            };
            let fallback_pool = TemplatePoolId(tp_meta.fallback);
            if tp_meta.elem_len == 0 && target_pool != empty_pool_id {
                continue;
            }

            let attach_inside =
                src_bb.contains(tgt_jigsaw_pos[0], tgt_jigsaw_pos[1], tgt_jigsaw_pos[2]);
            let children_free_idx = if attach_inside {
                *source_free_idx.get_or_insert_with(|| {
                    let idx = free_regions.len();
                    free_regions.push((src_bb, Vec::new()));
                    idx
                })
            } else {
                node.free_idx
            };
            let mut candidates = if node.depth < cfg.size {
                shuffled_pool_elements(target_pool, rng)
            } else {
                Vec::new()
            };
            if fallback_pool != empty_pool_id {
                candidates.extend(shuffled_pool_elements(fallback_pool, rng));
            }

            'cand_loop: for cand_el in candidates {
                if matches!(cand_el.kind, StaticPoolElementKind::Empty) {
                    break;
                }
                if let StaticPoolElementKind::Feature(feat_id) = cand_el.kind {
                    let f_bb = BoundingBox::new(
                        tgt_jigsaw_pos[0],
                        tgt_jigsaw_pos[1],
                        tgt_jigsaw_pos[2],
                        tgt_jigsaw_pos[0],
                        tgt_jigsaw_pos[1],
                        tgt_jigsaw_pos[2],
                    );
                    if outer_bounds.contains(
                        tgt_jigsaw_pos[0],
                        tgt_jigsaw_pos[1],
                        tgt_jigsaw_pos[2],
                    ) {
                        pieces.push(StructurePiece::Feature {
                            feature_id: feat_id,
                            pos: tgt_jigsaw_pos,
                            bounding_box: f_bb,
                            projection: cand_el.projection,
                            ground_level_delta: 0,
                        });
                        break 'cand_loop;
                    }
                    continue;
                }
                let Some((tgt_tid, tgt_proc, tgt_legacy, tgt_oliq)) = element_as_single(cand_el)
                else {
                    continue;
                };
                for tgt_rot in Rotation::shuffled(rng) {
                    let tgt_jigsaws = template_jigsaws(tgt_tid, [0, 0, 0], tgt_rot, rng);
                    let hack_bb =
                        template_bounding_box(tgt_tid, [0, 0, 0], tgt_rot, Mirror::None, [0, 0, 0]);
                    let expand_to = if cfg.use_expansion_hack && hack_bb.y_span() <= 16 {
                        let mut mx = 0;
                        for tj in &tgt_jigsaws {
                            let s = tj.front_step();
                            let adj = [tj.pos[0] + s[0], tj.pos[1] + s[1], tj.pos[2] + s[2]];
                            if hack_bb.contains(adj[0], adj[1], adj[2]) {
                                let cp = aliases.lookup(tj.pool_id, tj.pool_str_idx);
                                mx = mx.max(pool_max_size(cp));
                            }
                        }
                        mx
                    } else {
                        0
                    };

                    for tgt_j in &tgt_jigsaws {
                        if !src_j.can_attach(tgt_j) {
                            continue;
                        }
                        let raw_pos = [
                            tgt_jigsaw_pos[0] - tgt_j.pos[0],
                            tgt_jigsaw_pos[1] - tgt_j.pos[1],
                            tgt_jigsaw_pos[2] - tgt_j.pos[2],
                        ];
                        let raw_bb = template_bounding_box(
                            tgt_tid,
                            raw_pos,
                            tgt_rot,
                            Mirror::None,
                            [0, 0, 0],
                        );
                        let tgt_rigid = cand_el.projection == Projection::Rigid;
                        let tgt_j_local_y = tgt_j.pos[1];
                        let delta_y = src_j_local_y - tgt_j_local_y + step[1];
                        let tgt_box_y = if src_rigid && tgt_rigid {
                            src_bb.min_y + delta_y
                        } else {
                            let base_h = match src_j_base_h {
                                Some(h) => h,
                                None => {
                                    let h = height_fn(
                                        src_j.pos[0],
                                        src_j.pos[2],
                                        HeightmapType::WorldSurfaceWg,
                                    );
                                    src_j_base_h = Some(h);
                                    h
                                }
                            };
                            base_h - tgt_j_local_y
                        };
                        let y_off = tgt_box_y - raw_bb.min_y;
                        let mut tgt_bb = raw_bb.moved(0, y_off, 0);
                        let tgt_pos = [raw_pos[0], raw_pos[1] + y_off, raw_pos[2]];
                        if expand_to > 0 {
                            let span = (expand_to + 1).max(tgt_bb.y_span());
                            tgt_bb.max_y = tgt_bb.max_y.max(tgt_bb.min_y + span);
                        }

                        // Bounds & 0.25-deflated AABB collision check (JigsawPlacement.java:358-359)
                        let (bounds, occupied) = &free_regions[children_free_idx];
                        if jigsaw_deflated_collides(tgt_bb, *bounds, occupied) {
                            continue;
                        }

                        free_regions[children_free_idx].1.push(tgt_bb);
                        let tgt_gld = if tgt_rigid { src_gld - delta_y } else { 0 };
                        let junction_y = if src_rigid {
                            src_bb.min_y + src_j_local_y
                        } else if tgt_rigid {
                            tgt_box_y + tgt_j_local_y
                        } else {
                            src_j_base_h.unwrap_or(src_bb.min_y) + delta_y / 2
                        };
                        let src_junc = JigsawJunction {
                            source_x: tgt_jigsaw_pos[0],
                            source_ground_y: junction_y - src_j_local_y + src_gld,
                            source_z: tgt_jigsaw_pos[2],
                            delta_y,
                            dest_projection: cand_el.projection,
                        };
                        let tgt_junc = JigsawJunction {
                            source_x: src_j.pos[0],
                            source_ground_y: junction_y - tgt_j_local_y + tgt_gld,
                            source_z: src_j.pos[2],
                            delta_y: -delta_y,
                            dest_projection: src_proj,
                        };
                        if let StructurePiece::Template { junctions, .. } =
                            &mut pieces[node.piece_idx]
                        {
                            junctions.push(src_junc);
                        }
                        let new_idx = pieces.len();
                        pieces.push(StructurePiece::Template {
                            template_id: tgt_tid,
                            pos: tgt_pos,
                            rotation: tgt_rot,
                            mirror: Mirror::None,
                            pivot: [0, 0, 0],
                            processor_list: tgt_proc,
                            legacy: tgt_legacy,
                            liquid_settings: tgt_oliq.unwrap_or(cfg.liquid_settings),
                            palette_index: 0,
                            ground_level_delta: tgt_gld,
                            projection: cand_el.projection,
                            bounding_box: tgt_bb,
                            junctions: vec![tgt_junc],
                            ruined_portal_props: None,
                        });
                        if node.depth < cfg.size {
                            seq += 1;
                            queue.push(PendingJigsawNode {
                                priority: src_j.placement_priority,
                                seq,
                                piece_idx: new_idx,
                                depth: node.depth + 1,
                                free_idx: children_free_idx,
                            });
                        }
                        break 'cand_loop;
                    }
                }
            }
        }
    }

    Some(pieces)
}

// ---------------------------------------------------------------------------
// Structure Block Placement Sink & Rasterization
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedLootChestMeta {
    pub pos: [i32; 3],
    pub loot_table: &'static str,
    pub seed: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedSpawnerMeta {
    pub pos: [i32; 3],
    pub entity_id: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedBlockEntityMeta {
    pub pos: [i32; 3],
    pub block_state: VanillaBlockState,
    pub data_marker: &'static str,
}

pub trait StructureBlockSink {
    fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState;
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState);
    fn add_loot_chest(&mut self, meta: PlacedLootChestMeta);
    fn add_spawner(&mut self, meta: PlacedSpawnerMeta);
    fn add_block_entity_meta(&mut self, meta: PlacedBlockEntityMeta);
    fn add_entity(&mut self, _meta: PlacedEntityMeta) {}
    fn world_gen_region_mut(&mut self) -> Option<&mut dyn WorldGenRegion> {
        None
    }
}

#[derive(Debug, Default)]
pub struct StructureMetadataBuffer {
    pub loot_chests: Vec<PlacedLootChestMeta>,
    pub spawners: Vec<PlacedSpawnerMeta>,
    pub block_entities: Vec<PlacedBlockEntityMeta>,
    pub entities: Vec<PlacedEntityMeta>,
}

pub struct RegionStructureSink<'a> {
    pub region: &'a mut dyn WorldGenRegion,
    pub meta: StructureMetadataBuffer,
}

impl<'a> RegionStructureSink<'a> {
    pub fn new(region: &'a mut dyn WorldGenRegion) -> Self {
        Self {
            region,
            meta: StructureMetadataBuffer::default(),
        }
    }
}

impl StructureBlockSink for RegionStructureSink<'_> {
    #[inline]
    fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState {
        self.region.get_block(x, y, z)
    }

    #[inline]
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) {
        let _ = self.region.set_block(x, y, z, state);
    }

    fn add_loot_chest(&mut self, meta: PlacedLootChestMeta) {
        self.meta.loot_chests.push(meta);
    }

    fn add_spawner(&mut self, meta: PlacedSpawnerMeta) {
        self.meta.spawners.push(meta);
    }

    fn add_block_entity_meta(&mut self, meta: PlacedBlockEntityMeta) {
        self.meta.block_entities.push(meta);
    }

    fn add_entity(&mut self, meta: PlacedEntityMeta) {
        self.meta.entities.push(meta);
    }

    fn world_gen_region_mut(&mut self) -> Option<&mut dyn WorldGenRegion> {
        Some(self.region)
    }
}

pub fn place_structure_start(
    start: &StructureStart,
    world_seed: i64,
    clip: BoundingBox,
    sink: &mut dyn StructureBlockSink,
) {
    let mut rng = WorldgenRandom::new_xoroshiro(
        world_seed ^ mth_get_seed(start.chunk_pos.x, 0, start.chunk_pos.z),
    );
    let structure_void = blocks::block_from_name("structure_void")
        .and_then(blocks::default_state)
        .unwrap_or(VanillaBlockState::AIR);
    let jigsaw_id = blocks::block_from_name("jigsaw");
    let structure_block_id = blocks::block_from_name("structure_block");
    let mut rle_buf = Vec::new();

    for piece in &start.pieces {
        if !piece.bounding_box().intersects(clip) {
            continue;
        }
        match piece {
            StructurePiece::Template {
                template_id,
                pos,
                rotation,
                mirror,
                pivot,
                processor_list,
                legacy,
                liquid_settings,
                palette_index,
                ruined_portal_props,
                ..
            } => {
                let Some(slice) = template_shard_data(*template_id) else {
                    continue;
                };
                decode_template_rle(&slice, &mut rle_buf);
                let sx = usize::from(slice.entry.size[0]);
                let sy = usize::from(slice.entry.size[1]);
                let sz = usize::from(slice.entry.size[2]);
                let pal_len = usize::from(slice.entry.palette_len());
                let pal_idx =
                    (*palette_index).min(usize::from(slice.entry.pal_count).saturating_sub(1));
                let pal_offset = pal_idx * pal_len;

                let mut cells: Vec<ProcessedCell> = Vec::new();
                for ly in 0..sy {
                    for lz in 0..sz {
                        for lx in 0..sx {
                            let val = rle_buf[(ly * sz + lz) * sx + lx];
                            if val == 0 {
                                continue;
                            }
                            let raw_state = slice
                                .palettes
                                .get(pal_offset + usize::from(val - 1))
                                .copied()
                                .unwrap_or(0);
                            let st = VanillaBlockState(u32::from(raw_state));
                            if st == structure_void {
                                continue;
                            }
                            let bid = blocks::state_to_block(st);
                            if bid == structure_block_id {
                                continue;
                            }
                            let rel = transform_relative_pos(
                                [lx as i32, ly as i32, lz as i32],
                                *mirror,
                                *rotation,
                                *pivot,
                            );
                            let wx = pos[0] + rel[0];
                            let wy = pos[1] + rel[1];
                            let wz = pos[2] + rel[2];
                            if !clip.contains(wx, wy, wz) {
                                continue;
                            }
                            let mut final_st = rotate_state(st, *rotation, *mirror);
                            if bid == jigsaw_id {
                                // Replace jigsaw with its final_state
                                for j in slice.jigsaws {
                                    if usize::from(j.pos[0]) == lx
                                        && usize::from(j.pos[1]) == ly
                                        && usize::from(j.pos[2]) == lz
                                    {
                                        final_st = rotate_state(
                                            VanillaBlockState(u32::from(j.final_state)),
                                            *rotation,
                                            *mirror,
                                        );
                                        break;
                                    }
                                }
                            }
                            cells.push(ProcessedCell {
                                pos: [wx, wy, wz],
                                state: final_st,
                                loot_table: None,
                            });
                        }
                    }
                }

                // Legacy single pool element ignores air blocks
                if *legacy {
                    cells.retain(|c| !blocks::is_air(c.state));
                }

                apply_processor_list(*processor_list, world_seed, *pos, &mut cells, |x, y, z| {
                    sink.get_block(x, y, z)
                });

                // Apply ruined portal mossiness / blackstone replacement if present
                if let Some(rp) = ruined_portal_props {
                    let mossy_stone = blocks::default_state_by_name("mossy_stone_bricks");
                    let mossy_cobble = blocks::default_state_by_name("mossy_cobblestone");
                    let blackstone = blocks::default_state_by_name("polished_blackstone_bricks");
                    let stone_bricks_id = blocks::block_from_name("stone_bricks");
                    let cobble_id = blocks::block_from_name("cobblestone");
                    for c in &mut cells {
                        let bid = blocks::state_to_block(c.state);
                        if rp.replace_with_blackstone && bid == stone_bricks_id {
                            if let Some(bs) = blackstone {
                                c.state = bs;
                            }
                        } else if rp.mossiness > 0.0 && rng.next_float() < rp.mossiness {
                            if bid == stone_bricks_id {
                                if let Some(ms) = mossy_stone {
                                    c.state = ms;
                                }
                            } else if bid == cobble_id
                                && let Some(mc) = mossy_cobble
                            {
                                c.state = mc;
                            }
                        }
                    }
                }

                let water_id = blocks::block_from_name("water");
                for cell in &cells {
                    let mut st = cell.state;
                    if *liquid_settings == LiquidSettings::ApplyWaterlogging
                        && blocks::state_to_block(sink.get_block(
                            cell.pos[0],
                            cell.pos[1],
                            cell.pos[2],
                        )) == water_id
                        && let Some(wl) = blocks::with_property(st, "waterlogged", "true")
                    {
                        st = wl;
                    }
                    sink.set_block(cell.pos[0], cell.pos[1], cell.pos[2], st);
                    if let Some(lt) = cell.loot_table {
                        sink.add_loot_chest(PlacedLootChestMeta {
                            pos: cell.pos,
                            loot_table: lt,
                            seed: rng.next_long(),
                        });
                    }
                }

                // Emit template BE markers (loot containers, barrels, pots, spawners, trial spawners, vaults, data markers)
                let template_name = TEMPLATE_NAMES
                    .get(usize::from(template_id.0))
                    .copied()
                    .unwrap_or("");
                let chest_id = blocks::block_from_name("chest");
                let trapped_chest_id = blocks::block_from_name("trapped_chest");
                let barrel_id = blocks::block_from_name("barrel");
                let chest_default = chest_id
                    .and_then(blocks::default_state)
                    .unwrap_or(VanillaBlockState::AIR);

                for m in slice.be_markers {
                    let rel = transform_relative_pos(
                        [
                            i32::from(m.pos[0]),
                            i32::from(m.pos[1]),
                            i32::from(m.pos[2]),
                        ],
                        *mirror,
                        *rotation,
                        *pivot,
                    );
                    let wx = pos[0] + rel[0];
                    let wy = pos[1] + rel[1];
                    let wz = pos[2] + rel[2];
                    if !clip.contains(wx, wy, wz) {
                        continue;
                    }
                    let label = str_by_idx(m.label_idx);
                    match m.kind {
                        0..=3 | 8 => {
                            if !label.is_empty() {
                                sink.add_loot_chest(PlacedLootChestMeta {
                                    pos: [wx, wy, wz],
                                    loot_table: label,
                                    seed: rng.next_long(),
                                });
                            } else {
                                sink.add_block_entity_meta(PlacedBlockEntityMeta {
                                    pos: [wx, wy, wz],
                                    block_state: sink.get_block(wx, wy, wz),
                                    data_marker: "",
                                });
                            }
                        }
                        4 => {
                            sink.add_spawner(PlacedSpawnerMeta {
                                pos: [wx, wy, wz],
                                entity_id: if label.is_empty() {
                                    "minecraft:pig"
                                } else {
                                    label
                                },
                            });
                        }
                        5 => {
                            sink.add_block_entity_meta(PlacedBlockEntityMeta {
                                pos: [wx, wy, wz],
                                block_state: sink.get_block(wx, wy, wz),
                                data_marker: if label.is_empty() {
                                    "minecraft:trial_spawner"
                                } else {
                                    label
                                },
                            });
                        }
                        6 => {
                            sink.add_block_entity_meta(PlacedBlockEntityMeta {
                                pos: [wx, wy, wz],
                                block_state: sink.get_block(wx, wy, wz),
                                data_marker: if label.is_empty() {
                                    "minecraft:vault"
                                } else {
                                    label
                                },
                            });
                        }
                        7 => {
                            let is_container = |st: VanillaBlockState| {
                                let bid = blocks::state_to_block(st);
                                bid == chest_id || bid == trapped_chest_id || bid == barrel_id
                            };
                            match label {
                                "Chest" | "map_chest" | "treasure_chest" | "supply_chest" => {
                                    let loot_table = match label {
                                        "Chest" => "minecraft:chests/end_city_treasure",
                                        "map_chest" => "minecraft:chests/shipwreck_map",
                                        "treasure_chest" => "minecraft:chests/shipwreck_treasure",
                                        _ => "minecraft:chests/shipwreck_supply",
                                    };
                                    let target_pos = if is_container(sink.get_block(wx, wy - 1, wz))
                                    {
                                        [wx, wy - 1, wz]
                                    } else if is_container(sink.get_block(wx, wy, wz)) {
                                        [wx, wy, wz]
                                    } else {
                                        sink.set_block(wx, wy - 1, wz, chest_default);
                                        [wx, wy - 1, wz]
                                    };
                                    sink.add_loot_chest(PlacedLootChestMeta {
                                        pos: target_pos,
                                        loot_table,
                                        seed: rng.next_long(),
                                    });
                                }
                                "chest" => {
                                    let loot_table = if template_name.contains("igloo") {
                                        "minecraft:chests/igloo_chest"
                                    } else if template_name.contains("big") {
                                        "minecraft:chests/underwater_ruin_big"
                                    } else if template_name.contains("ruin") {
                                        "minecraft:chests/underwater_ruin_small"
                                    } else {
                                        "minecraft:chests/igloo_chest"
                                    };
                                    if !is_container(sink.get_block(wx, wy, wz)) {
                                        sink.set_block(wx, wy, wz, chest_default);
                                    }
                                    sink.add_loot_chest(PlacedLootChestMeta {
                                        pos: [wx, wy, wz],
                                        loot_table,
                                        seed: rng.next_long(),
                                    });
                                }
                                "ChestWest" | "ChestEast" | "ChestSouth" | "ChestNorth" => {
                                    let dir = match label {
                                        "ChestWest" => "west",
                                        "ChestEast" => "east",
                                        "ChestSouth" => "south",
                                        _ => "north",
                                    };
                                    let oriented =
                                        blocks::with_property(chest_default, "facing", dir)
                                            .unwrap_or(chest_default);
                                    sink.set_block(
                                        wx,
                                        wy,
                                        wz,
                                        rotate_state(oriented, *rotation, *mirror),
                                    );
                                    sink.add_loot_chest(PlacedLootChestMeta {
                                        pos: [wx, wy, wz],
                                        loot_table: "minecraft:chests/woodland_mansion",
                                        seed: rng.next_long(),
                                    });
                                }
                                "Sentry" => {
                                    sink.add_entity(PlacedEntityMeta {
                                        pos: [
                                            f64::from(wx) + 0.5,
                                            f64::from(wy),
                                            f64::from(wz) + 0.5,
                                        ],
                                        entity_id: "minecraft:shulker",
                                        yaw: 0.0,
                                        pitch: 0.0,
                                        item: None,
                                        persistent: true,
                                    });
                                }
                                "Elytra" => {
                                    sink.add_entity(PlacedEntityMeta {
                                        pos: [
                                            f64::from(wx) + 0.5,
                                            f64::from(wy) + 0.5,
                                            f64::from(wz) + 0.5,
                                        ],
                                        entity_id: "minecraft:item_frame",
                                        yaw: 0.0,
                                        pitch: 0.0,
                                        item: Some("minecraft:elytra"),
                                        persistent: true,
                                    });
                                }
                                "drowned" => {
                                    sink.add_entity(PlacedEntityMeta {
                                        pos: [
                                            f64::from(wx) + 0.5,
                                            f64::from(wy),
                                            f64::from(wz) + 0.5,
                                        ],
                                        entity_id: "minecraft:drowned",
                                        yaw: 0.0,
                                        pitch: 0.0,
                                        item: None,
                                        persistent: true,
                                    });
                                }
                                "Mage" => {
                                    sink.add_entity(PlacedEntityMeta {
                                        pos: [
                                            f64::from(wx) + 0.5,
                                            f64::from(wy),
                                            f64::from(wz) + 0.5,
                                        ],
                                        entity_id: "minecraft:evoker",
                                        yaw: 0.0,
                                        pitch: 0.0,
                                        item: None,
                                        persistent: true,
                                    });
                                }
                                "Warrior" => {
                                    sink.add_entity(PlacedEntityMeta {
                                        pos: [
                                            f64::from(wx) + 0.5,
                                            f64::from(wy),
                                            f64::from(wz) + 0.5,
                                        ],
                                        entity_id: "minecraft:vindicator",
                                        yaw: 0.0,
                                        pitch: 0.0,
                                        item: None,
                                        persistent: true,
                                    });
                                }
                                "Group of Allays" => {
                                    let count = rng.next_int_between_inclusive(1, 3);
                                    for _ in 0..count {
                                        sink.add_entity(PlacedEntityMeta {
                                            pos: [
                                                f64::from(wx) + 0.5,
                                                f64::from(wy),
                                                f64::from(wz) + 0.5,
                                            ],
                                            entity_id: "minecraft:allay",
                                            yaw: 0.0,
                                            pitch: 0.0,
                                            item: None,
                                            persistent: true,
                                        });
                                    }
                                }
                                _ => {
                                    sink.add_block_entity_meta(PlacedBlockEntityMeta {
                                        pos: [wx, wy, wz],
                                        block_state: sink.get_block(wx, wy, wz),
                                        data_marker: label,
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                }

                // Emit template entity markers (`slice.entities`, 288 total across templates)
                for ent in slice.entities {
                    let entity_id = str_by_idx(ent.entity_idx);
                    if entity_id.is_empty() {
                        continue;
                    }
                    let rel = transform_relative_vec3(
                        [
                            f64::from(ent.pos_q16[0]) / 16.0,
                            f64::from(ent.pos_q16[1]) / 16.0,
                            f64::from(ent.pos_q16[2]) / 16.0,
                        ],
                        *mirror,
                        *rotation,
                        *pivot,
                    );
                    let wx = f64::from(pos[0]) + rel[0];
                    let wy = f64::from(pos[1]) + rel[1];
                    let wz = f64::from(pos[2]) + rel[2];
                    if !clip.contains(wx.floor() as i32, wy.floor() as i32, wz.floor() as i32) {
                        continue;
                    }
                    sink.add_entity(PlacedEntityMeta {
                        pos: [wx, wy, wz],
                        entity_id,
                        yaw: 0.0,
                        pitch: 0.0,
                        item: None,
                        persistent: true,
                    });
                }
            }
            StructurePiece::Feature {
                feature_id, pos, ..
            } => {
                if clip.contains(pos[0], pos[1], pos[2])
                    && let Some(region) = sink.world_gen_region_mut()
                {
                    let _ = place_named_placed_feature(*feature_id, region, &mut rng, *pos);
                }
            }
            StructurePiece::Procedural {
                bounding_box,
                kind,
                rotation,
                ..
            } => {
                dedicated::place_procedural_piece(
                    *kind,
                    *bounding_box,
                    *rotation,
                    clip,
                    &mut rng,
                    sink,
                );
            }
        }
    }
}

impl ShardTemplateEntry {
    #[inline]
    pub const fn palette_len(self) -> u16 {
        self.pal_len
    }
}

// ---------------------------------------------------------------------------
// StructureManager: Deterministic 8-Chunk Horizon Structure Start Planner
// ---------------------------------------------------------------------------

const MAX_STRUCTURE_STARTS_CACHE: usize = 4_096;

#[derive(Debug, Clone)]
pub struct StructurePlanner {
    pub dimension: DimensionId,
    pub seed: i64,
    pub stronghold_rings: Vec<ChunkPos>,
    starts_cache: BTreeMap<ChunkPos, Vec<StructureStart>>,
    starts_order: VecDeque<ChunkPos>,
}

impl StructurePlanner {
    pub fn new(
        dimension: DimensionId,
        seed: i64,
        biome_source: Option<(&VanillaBiomeSource, &VanillaNoiseRouter)>,
    ) -> Self {
        let stronghold_rings = if dimension == DimensionId::Overworld {
            if let Some(ss_id) = structure_set_from_name("minecraft:strongholds")
                && let StaticPlacement::ConcentricRings {
                    distance,
                    spread,
                    count,
                    preferred_biomes_lo,
                    preferred_biomes_hi,
                    ..
                } = STRUCTURE_SETS[usize::from(ss_id.0)].placement
            {
                generate_concentric_ring_positions(
                    seed,
                    distance,
                    spread,
                    count,
                    preferred_biomes_lo,
                    preferred_biomes_hi,
                    biome_source,
                )
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        Self {
            dimension,
            seed,
            stronghold_rings,
            starts_cache: BTreeMap::new(),
            starts_order: VecDeque::new(),
        }
    }

    pub fn is_placement_chunk_for_set(&self, set_idx: usize, chunk: ChunkPos) -> bool {
        let Some(ss) = STRUCTURE_SETS.get(set_idx) else {
            return false;
        };
        match ss.placement {
            StaticPlacement::ConcentricRings { .. } => self.stronghold_rings.contains(&chunk),
            StaticPlacement::RandomSpread {
                spacing,
                separation,
                spread_type,
                salt,
                freq_method,
                freq_bits,
                exclusion_zone,
                ..
            } => {
                let candidate = random_spread_chunk(
                    self.seed,
                    spacing,
                    separation,
                    spread_type,
                    salt,
                    chunk.x,
                    chunk.z,
                );
                if candidate != chunk {
                    return false;
                }
                if !check_frequency_reduction(
                    freq_method,
                    self.seed,
                    salt,
                    chunk.x,
                    chunk.z,
                    f32::from_bits(freq_bits),
                ) {
                    return false;
                }
                if let Some(ez) = exclusion_zone {
                    for dz in -ez.chunk_count..=ez.chunk_count {
                        for dx in -ez.chunk_count..=ez.chunk_count {
                            if self.is_placement_chunk_for_set(
                                usize::from(ez.other_set_id),
                                ChunkPos {
                                    x: chunk.x + dx,
                                    z: chunk.z + dz,
                                },
                            ) {
                                return false;
                            }
                        }
                    }
                }
                true
            }
        }
    }

    pub fn starts_at_source_chunk(
        &mut self,
        source_chunk: ChunkPos,
        biome_fn: &mut impl FnMut(i32, i32, i32) -> BiomeId,
        height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
    ) -> &[StructureStart] {
        if !self.starts_cache.contains_key(&source_chunk) {
            let built = self.compute_starts_at_source_chunk(source_chunk, biome_fn, height_fn);
            while self.starts_order.len() >= MAX_STRUCTURE_STARTS_CACHE {
                if let Some(old) = self.starts_order.pop_front() {
                    self.starts_cache.remove(&old);
                }
            }
            self.starts_cache.insert(source_chunk, built);
            self.starts_order.push_back(source_chunk);
        }
        self.starts_cache
            .get(&source_chunk)
            .map_or(&[], Vec::as_slice)
    }

    pub fn starts_affecting_chunk(
        &mut self,
        target_chunk: ChunkPos,
        biome_fn: &mut impl FnMut(i32, i32, i32) -> BiomeId,
        height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
    ) -> Vec<StructureStart> {
        let mut out = Vec::new();
        for dz in -STRUCTURE_READ_HORIZON_CHUNKS..=STRUCTURE_READ_HORIZON_CHUNKS {
            for dx in -STRUCTURE_READ_HORIZON_CHUNKS..=STRUCTURE_READ_HORIZON_CHUNKS {
                let src = ChunkPos {
                    x: target_chunk.x + dx,
                    z: target_chunk.z + dz,
                };
                for start in self.starts_at_source_chunk(src, biome_fn, height_fn) {
                    if start.bounding_box.is_close_to_chunk(target_chunk, 12) {
                        out.push(start.clone());
                    }
                }
            }
        }
        out
    }

    fn compute_starts_at_source_chunk(
        &self,
        chunk: ChunkPos,
        biome_fn: &mut impl FnMut(i32, i32, i32) -> BiomeId,
        height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
    ) -> Vec<StructureStart> {
        let mut out = Vec::new();
        let geo = self.dimension.geometry();
        let (min_y, gen_height, sea_level) = match self.dimension {
            DimensionId::Overworld => (-64, 384, 63),
            DimensionId::Nether => (0, 128, 32),
            DimensionId::End => (0, 128, 0),
        };
        let center_x = (chunk.x << 4) + 8;
        let center_z = (chunk.z << 4) + 8;
        let center_surf = height_fn(center_x, center_z, HeightmapType::WorldSurfaceWg);
        let center_biome = biome_fn(
            center_x,
            center_surf.clamp(min_y, geo.max_y() - 1),
            center_z,
        );

        for (set_idx, ss) in STRUCTURE_SETS.iter().enumerate().take(STRUCTURE_SET_COUNT) {
            if !self.is_placement_chunk_for_set(set_idx, chunk) {
                continue;
            }
            let entries = &STRUCTURE_SET_ENTRIES
                [usize::from(ss.entry_start)..usize::from(ss.entry_start + ss.entry_len)];
            let mut rng = WorldgenRandom::new_legacy(0);
            let leg = large_feature_seed(self.seed, chunk.x, chunk.z);
            rng.set_seed((leg.raw_seed() ^ 0x5DEECE66D_u64) as i64);

            // Pick structure by weight among those valid for dimension/biome
            let valid_entries: Vec<&StaticStructureSetEntry> = entries
                .iter()
                .filter(|e| {
                    let st = &STRUCTURES[usize::from(e.structure_id)];
                    structure_accepts_biome(st, center_biome)
                })
                .collect();
            if valid_entries.is_empty() {
                continue;
            }
            let chosen = if valid_entries.len() == 1 {
                valid_entries[0]
            } else {
                let total: u32 = valid_entries.iter().map(|e| e.weight).sum();
                let mut pick = rng.next_int_bound(total.max(1) as i32) as u32;
                let mut sel = valid_entries[0];
                for &e in &valid_entries {
                    if pick < e.weight {
                        sel = e;
                        break;
                    }
                    pick -= e.weight;
                }
                sel
            };

            let st_id = StructureId(chosen.structure_id);
            let st = &STRUCTURES[usize::from(st_id.0)];
            let ocean_surf = height_fn(center_x, center_z, HeightmapType::OceanFloorWg);
            let pieces = match st.kind {
                StaticStructureKind::Jigsaw(cfg) => assemble_jigsaw_structure(
                    &cfg,
                    self.seed,
                    chunk,
                    &mut rng,
                    min_y,
                    gen_height,
                    sea_level,
                    &mut *height_fn,
                ),
                StaticStructureKind::BuriedTreasure => {
                    Some(dedicated::build_buried_treasure(chunk))
                }
                StaticStructureKind::DesertPyramid => Some(dedicated::build_desert_pyramid(
                    chunk,
                    &mut rng,
                    center_surf,
                )),
                StaticStructureKind::JungleTemple => {
                    Some(dedicated::build_jungle_temple(chunk, &mut rng, center_surf))
                }
                StaticStructureKind::SwampHut => {
                    Some(dedicated::build_swamp_hut(chunk, &mut rng, center_surf))
                }
                StaticStructureKind::OceanMonument => {
                    Some(dedicated::build_ocean_monument(chunk, &mut rng))
                }
                StaticStructureKind::Stronghold => Some(dedicated::build_stronghold(
                    chunk, &mut rng, sea_level, min_y,
                )),
                StaticStructureKind::Mineshaft(mtype) => Some(dedicated::build_mineshaft(
                    chunk,
                    &mut rng,
                    mtype == MineshaftType::Mesa,
                    sea_level,
                    min_y,
                    center_surf,
                )),
                StaticStructureKind::NetherFortress => {
                    Some(dedicated::build_nether_fortress(chunk, &mut rng))
                }
                StaticStructureKind::Igloo => {
                    Some(dedicated::build_igloo(chunk, &mut rng, center_surf))
                }
                StaticStructureKind::Shipwreck { is_beached } => Some(dedicated::build_shipwreck(
                    chunk,
                    &mut rng,
                    is_beached,
                    if is_beached { center_surf } else { ocean_surf },
                )),
                StaticStructureKind::OceanRuin {
                    temp,
                    large_prob_bits,
                    cluster_prob_bits,
                } => Some(dedicated::build_ocean_ruin(
                    chunk,
                    &mut rng,
                    temp,
                    f32::from_bits(large_prob_bits),
                    f32::from_bits(cluster_prob_bits),
                    ocean_surf,
                )),
                StaticStructureKind::RuinedPortal {
                    setup_start,
                    setup_len,
                } => Some(dedicated::build_ruined_portal(
                    chunk,
                    &mut rng,
                    setup_start,
                    setup_len,
                    center_biome,
                    [sea_level, min_y, center_surf],
                )),
                StaticStructureKind::NetherFossil(hp) => Some(dedicated::build_nether_fossil(
                    chunk, &mut rng, hp, min_y, gen_height, sea_level,
                )),
                StaticStructureKind::EndCity => {
                    dedicated::build_end_city(chunk, &mut rng, center_surf)
                }
                StaticStructureKind::WoodlandMansion => {
                    dedicated::build_woodland_mansion(chunk, &mut rng, center_surf)
                }
            };
            if let Some(pieces) = pieces
                && !pieces.is_empty()
            {
                let mut agg_bb = pieces[0].bounding_box();
                for p in &pieces[1..] {
                    agg_bb = agg_bb.encapsulating(p.bounding_box());
                }
                if st.terrain_adaptation != TerrainAdaptation::None {
                    agg_bb = agg_bb.inflated_by(12);
                }
                out.push(StructureStart {
                    structure_id: st_id,
                    chunk_pos: chunk,
                    terrain_adaptation: st.terrain_adaptation,
                    step: st.step,
                    bounding_box: agg_bb,
                    pieces,
                });
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_biomes::{
        BIOME_BADLANDS, BIOME_DEEP_OCEAN, BIOME_DESERT, BIOME_END_HIGHLANDS, BIOME_NETHER_WASTES,
        BIOME_PLAINS, BIOME_SNOWY_PLAINS,
    };
    use crate::vanilla_features::StagedChunkRegion;

    #[test]
    fn structure_registries_match_exact_mc_26_3_counts_and_lookups() {
        assert_eq!(STRUCTURE_SET_COUNT, 21);
        assert_eq!(STRUCTURE_COUNT, 52);
        assert_eq!(TEMPLATE_POOL_COUNT, 245);
        assert_eq!(PROCESSOR_LIST_COUNT, 40);
        assert_eq!(TEMPLATE_COUNT, 1511);

        for (i, &name) in STRUCTURE_SET_NAMES.iter().enumerate() {
            assert_eq!(structure_set_from_name(name), Some(StructureSetId(i as u8)));
        }
        for (i, &name) in STRUCTURE_NAMES.iter().enumerate() {
            assert_eq!(structure_from_name(name), Some(StructureId(i as u8)));
        }
        for (i, &name) in TEMPLATE_POOL_NAMES.iter().enumerate() {
            assert_eq!(template_pool_from_name(name), Some(TemplatePoolId(i as u8)));
        }
        for (i, &name) in PROCESSOR_LIST_NAMES.iter().enumerate() {
            assert_eq!(
                processor_list_from_name(name),
                Some(ProcessorListId(i as u8))
            );
        }
        for (i, &name) in TEMPLATE_NAMES.iter().enumerate() {
            assert_eq!(template_from_name(name), Some(TemplateId(i as u16)));
        }
    }

    #[test]
    fn rle_template_decode_and_multi_palette_shipwreck_work() -> Result<(), String> {
        let tid = template_from_name("minecraft:shipwreck/with_mast")
            .ok_or_else(|| "missing shipwreck".to_owned())?;
        let slice = template_shard_data(tid).ok_or_else(|| "missing shard".to_owned())?;
        assert_eq!(slice.entry.pal_count, 8);
        let mut cells = Vec::new();
        decode_template_rle(&slice, &mut cells);
        let expected_len = usize::from(slice.entry.size[0])
            * usize::from(slice.entry.size[1])
            * usize::from(slice.entry.size[2]);
        assert_eq!(cells.len(), expected_len);
        assert!(cells.iter().any(|&v| v > 0));

        let igloo_top = template_from_name("minecraft:igloo/top")
            .ok_or_else(|| "missing igloo/top".to_owned())?;
        let ig_slice = template_shard_data(igloo_top).ok_or_else(|| "missing shard".to_owned())?;
        assert_eq!(ig_slice.entry.pal_count, 1);
        assert!(!ig_slice.be_markers.is_empty() || !ig_slice.rle_data.is_empty());
        Ok(())
    }

    #[test]
    fn concentric_rings_and_random_spread_placements_are_deterministic() {
        let rings_a =
            generate_concentric_ring_positions(12345, 32, 3, 128, u64::MAX, u64::MAX, None);
        let rings_b =
            generate_concentric_ring_positions(12345, 32, 3, 128, u64::MAX, u64::MAX, None);
        assert_eq!(rings_a.len(), 128);
        assert_eq!(rings_a, rings_b);

        let planner = StructurePlanner::new(DimensionId::Overworld, 12345, None);
        let villages_id = structure_set_from_name("minecraft:villages").map(|s| s.0 as usize);
        assert!(villages_id.is_some());
        if let Some(vid) = villages_id {
            let mut found = 0;
            for x in -40..=40 {
                for z in -40..=40 {
                    if planner.is_placement_chunk_for_set(vid, ChunkPos { x, z }) {
                        found += 1;
                    }
                }
            }
            assert!(found >= 4);
        }
    }

    #[test]
    fn jigsaw_placement_beardifier_and_dedicated_structures_execute_cleanly() -> Result<(), String>
    {
        let st_id = structure_from_name("minecraft:village_plains")
            .ok_or_else(|| "missing village_plains".to_owned())?;
        let st = &STRUCTURES[usize::from(st_id.0)];
        let StaticStructureKind::Jigsaw(cfg) = st.kind else {
            return Err("expected jigsaw".to_owned());
        };
        let mut rng = WorldgenRandom::new_xoroshiro(777);
        let pieces = assemble_jigsaw_structure(
            &cfg,
            777,
            ChunkPos { x: 0, z: 0 },
            &mut rng,
            -64,
            384,
            63,
            |_, _, _| 64,
        )
        .ok_or_else(|| "village failed to assemble".to_owned())?;
        assert!(pieces.len() >= 2);

        let mut agg_bb = pieces[0].bounding_box();
        for p in &pieces[1..] {
            agg_bb = agg_bb.encapsulating(p.bounding_box());
        }
        let start = StructureStart {
            structure_id: st_id,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: st.terrain_adaptation,
            step: st.step,
            bounding_box: agg_bb,
            pieces,
        };
        let beard = Beardifier::for_chunk(ChunkPos { x: 0, z: 0 }, std::slice::from_ref(&start));
        let mut any_nonzero = false;
        for y in 60..70 {
            if beard.sample(4, y, 4).abs() > 0.0 {
                any_nonzero = true;
                break;
            }
        }
        assert!(any_nonzero);

        // Stronghold guarantees 12-frame End Portal room + Silverfish spawner
        let mut sh_rng = WorldgenRandom::new_xoroshiro(42);
        let sh_pieces =
            dedicated::build_stronghold(ChunkPos { x: 10, z: 10 }, &mut sh_rng, 63, -64);
        assert!(sh_pieces.iter().any(|p| matches!(
            p,
            StructurePiece::Procedural {
                kind: ProceduralPieceKind::StrongholdPortalRoom,
                ..
            }
        )));
        let sh_start = StructureStart {
            structure_id: structure_from_name("minecraft:stronghold")
                .ok_or_else(|| "missing stronghold".to_owned())?,
            chunk_pos: ChunkPos { x: 10, z: 10 },
            terrain_adaptation: TerrainAdaptation::Bury,
            step: GenerationStep::SurfaceStructures,
            bounding_box: BoundingBox::new(100, -50, 100, 260, 40, 260),
            pieces: sh_pieces,
        };
        let mut region = StagedChunkRegion::new_filled(
            42,
            ChunkPos { x: 10, z: 10 },
            -64,
            384,
            63,
            VanillaBlockState::AIR,
            BIOME_PLAINS,
        )
        .map_err(|e| format!("{e:?}"))?;
        let clip = BoundingBox::from_chunk(ChunkPos { x: 10, z: 10 }, -64, 319).inflated_by(16);
        let mut sink = RegionStructureSink::new(&mut region);
        place_structure_start(&sh_start, 42, clip, &mut sink);
        assert!(
            sink.meta
                .spawners
                .iter()
                .any(|s| s.entity_id == "minecraft:silverfish")
        );

        // Verify DesertPyramid, NetherFortress, EndCity, RuinedPortal, Shipwreck, OceanRuin, BuriedTreasure, Mineshaft
        let mut d_rng = WorldgenRandom::new_xoroshiro(99);
        let dp = dedicated::build_desert_pyramid(ChunkPos { x: 0, z: 0 }, &mut d_rng, 68);
        assert_eq!(dp.len(), 1);
        assert!(structure_accepts_biome(
            &STRUCTURES[usize::from(st_id.0)],
            BIOME_PLAINS
        ));
        let fort = dedicated::build_nether_fortress(ChunkPos { x: 0, z: 0 }, &mut d_rng);
        assert_eq!(fort.len(), 4);
        let ec = dedicated::build_end_city(ChunkPos { x: 20, z: 20 }, &mut d_rng, 64);
        assert!(ec.is_some());
        let ms = dedicated::build_mineshaft(ChunkPos { x: 0, z: 0 }, &mut d_rng, true, 63, -64, 70);
        assert_eq!(ms.len(), 5);
        assert!(structure_accepts_biome(
            &STRUCTURES[usize::from(
                structure_from_name("minecraft:mineshaft_mesa")
                    .ok_or_else(|| "missing mineshaft_mesa".to_owned())?
                    .0
            )],
            BIOME_BADLANDS
        ));
        assert!(structure_accepts_biome(
            &STRUCTURES[usize::from(
                structure_from_name("minecraft:desert_pyramid")
                    .ok_or_else(|| "missing desert_pyramid".to_owned())?
                    .0
            )],
            BIOME_DESERT
        ));
        assert!(structure_accepts_biome(
            &STRUCTURES[usize::from(
                structure_from_name("minecraft:monument")
                    .ok_or_else(|| "missing monument".to_owned())?
                    .0
            )],
            BIOME_DEEP_OCEAN
        ));
        assert!(structure_accepts_biome(
            &STRUCTURES[usize::from(
                structure_from_name("minecraft:fortress")
                    .ok_or_else(|| "missing fortress".to_owned())?
                    .0
            )],
            BIOME_NETHER_WASTES
        ));
        assert!(structure_accepts_biome(
            &STRUCTURES[usize::from(
                structure_from_name("minecraft:end_city")
                    .ok_or_else(|| "missing end_city".to_owned())?
                    .0
            )],
            BIOME_END_HIGHLANDS
        ));
        assert!(structure_accepts_biome(
            &STRUCTURES[usize::from(
                structure_from_name("minecraft:igloo")
                    .ok_or_else(|| "missing igloo".to_owned())?
                    .0
            )],
            BIOME_SNOWY_PLAINS
        ));

        // Verify BUG-S2-01 (mirrored ruined portal bounding box), BUG-S2-02 (EndCity / Mansion rotations),
        // BUG-S2-03 (rail shape rotation & mirror), and minecraft:empty pool fallback = 124.
        assert_eq!(
            template_pool_from_name("minecraft:empty"),
            Some(TemplatePoolId(124))
        );
        assert_eq!(
            PoolAliasLookup::default().lookup(None, 0),
            TemplatePoolId(124)
        );

        let rail = blocks::default_state_by_name("minecraft:rail")
            .ok_or_else(|| "missing rail".to_owned())?;
        let rail_asc_n = blocks::with_property(rail, "shape", "ascending_north")
            .ok_or_else(|| "missing ascending_north".to_owned())?;
        let rail_rot90 = rotate_state(rail_asc_n, Rotation::Clockwise90, Mirror::None);
        assert_eq!(
            blocks::get_property(rail_rot90, "shape"),
            Some("ascending_east")
        );
        let rail_mir = rotate_state(rail_asc_n, Rotation::None, Mirror::LeftRight);
        assert_eq!(
            blocks::get_property(rail_mir, "shape"),
            Some("ascending_south")
        );
        let rail_se = blocks::with_property(rail, "shape", "south_east")
            .ok_or_else(|| "missing south_east".to_owned())?;
        assert_eq!(
            blocks::get_property(
                rotate_state(rail_se, Rotation::CounterClockwise90, Mirror::None),
                "shape"
            ),
            Some("north_east")
        );
        assert_eq!(
            blocks::get_property(
                rotate_state(rail_se, Rotation::None, Mirror::FrontBack),
                "shape"
            ),
            Some("south_west")
        );

        let portal_tid = templates::template_from_name("minecraft:ruined_portal/portal_1")
            .ok_or_else(|| "missing portal_1".to_owned())?;
        let portal_bb = template_bounding_box(
            portal_tid,
            [0, 64, 0],
            Rotation::Clockwise90,
            Mirror::FrontBack,
            [3, 0, 3],
        );
        if let Some(slice) = templates::template_shard_data(portal_tid) {
            for ly in 0..i32::from(slice.entry.size[1]) {
                for lz in 0..i32::from(slice.entry.size[2]) {
                    for lx in 0..i32::from(slice.entry.size[0]) {
                        let rel = transform_relative_pos(
                            [lx, ly, lz],
                            Mirror::FrontBack,
                            Rotation::Clockwise90,
                            [3, 0, 3],
                        );
                        assert!(portal_bb.contains(rel[0], 64 + rel[1], rel[2]));
                    }
                }
            }
        }

        for seed_i in 0_i64..16 {
            let mut m_rng = WorldgenRandom::new_xoroshiro(seed_i);
            if let Some(m_pieces) =
                dedicated::build_woodland_mansion(ChunkPos { x: 4, z: 4 }, &mut m_rng, 70)
            {
                assert!(m_pieces.len() >= 2);
                let entrance_bb = m_pieces[0].bounding_box();
                let wing_a_bb = m_pieces[1].bounding_box();
                assert!(
                    entrance_bb.inflated_by(1).intersects(wing_a_bb),
                    "mansion wing should stay connected to entrance under rotation"
                );
            }
            let mut e_rng = WorldgenRandom::new_xoroshiro(seed_i + 100);
            if let Some(e_pieces) =
                dedicated::build_end_city(ChunkPos { x: 20, z: 20 }, &mut e_rng, 64)
            {
                assert!(e_pieces.len() >= 2);
                let base_bb = e_pieces[0].bounding_box();
                let second_bb = e_pieces[1].bounding_box();
                assert!(
                    base_bb.inflated_by(1).intersects(second_bb),
                    "end city second floor should stay aligned with base floor under rotation"
                );
            }
        }

        let mut planner = StructurePlanner::new(DimensionId::End, 777, None);
        let mut b_fn = |_x: i32, _y: i32, _z: i32| BIOME_END_HIGHLANDS;
        let mut h_fn = |_x: i32, _z: i32, _hm: HeightmapType| 64;
        for i in 0_i32..(MAX_STRUCTURE_STARTS_CACHE as i32 + 32) {
            let _ = planner.starts_at_source_chunk(ChunkPos { x: i, z: 0 }, &mut b_fn, &mut h_fn);
        }
        assert!(planner.starts_cache.len() <= MAX_STRUCTURE_STARTS_CACHE);
        Ok(())
    }
}
