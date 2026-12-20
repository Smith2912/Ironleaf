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
        if self.target_idx != target.name_idx {
            return false;
        }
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
        tf == opp && (!self.aligned_joint || st == tt)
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
    // Only the relative connectors are immutable. Translation, random
    // draws and the stable priority sort belong to each placement. Keep
    // at most 16 entries per template and rotation across all worlds.
    static ROTATED: [OnceLock<Box<[JigsawBlockInfo]>>; TEMPLATE_COUNT * 4] =
        [const { OnceLock::new() }; TEMPLATE_COUNT * 4];
    let slot = usize::from(id.0) * 4 + rot as usize;
    let mut out = if slice.jigsaws.len() <= 16
        && let Some(cache) = ROTATED.get(slot)
    {
        cache
            .get_or_init(|| relative_jigsaws(&slice, rot).into_boxed_slice())
            .to_vec()
    } else {
        relative_jigsaws(&slice, rot)
    };
    if pos != [0; 3] {
        for info in &mut out {
            for (axis, offset) in info.pos.iter_mut().zip(pos) {
                *axis += offset;
            }
        }
    }
    shuffle_jigsaws(&mut out, rng);
    out
}

fn shuffle_jigsaws(out: &mut [JigsawBlockInfo], rng: &mut WorldgenRandom) {
    // Fisher-Yates shuffle, then stable-sort descending by selection_priority
    for i in (1..out.len()).rev() {
        let j = rng.next_int_bound((i + 1) as i32) as usize;
        out.swap(i, j);
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.selection_priority));
}

fn relative_jigsaws(slice: &TemplateShardSlice, rot: Rotation) -> Vec<JigsawBlockInfo> {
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
            pos: rel,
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

// ---------------------------------------------------------------------------
// VoxelShape Boolean Ops (`Shapes.java`, `BitSetDiscreteVoxelShape.java`, `IndirectMerger.java`)
// ---------------------------------------------------------------------------

const SHAPE_EPSILON: f64 = 1.0e-7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShapeBooleanOp {
    #[cfg(test)]
    OnlyFirst,
    #[cfg(test)]
    OnlySecond,
    Or,
    NotSame,
}

impl ShapeBooleanOp {
    #[inline]
    const fn apply(self, first: bool, second: bool) -> bool {
        match self {
            #[cfg(test)]
            Self::OnlyFirst => first && !second,
            #[cfg(test)]
            Self::OnlySecond => second && !first,
            Self::Or => first || second,
            Self::NotSame => first != second,
        }
    }
}

struct IndirectMerger {
    result: Vec<f64>,
    first_indices: Vec<isize>,
    second_indices: Vec<isize>,
}

impl IndirectMerger {
    fn new(
        first: &[f64],
        second: &[f64],
        first_only_matters: bool,
        second_only_matters: bool,
    ) -> Self {
        let mut last_value = f64::NAN;
        let first_size = first.len();
        let second_size = second.len();
        let cap = first_size + second_size;
        let mut result = Vec::with_capacity(cap);
        let mut first_indices = Vec::with_capacity(cap);
        let mut second_indices = Vec::with_capacity(cap);
        let can_skip_first = !first_only_matters;
        let can_skip_second = !second_only_matters;
        let mut first_index = 0_usize;
        let mut second_index = 0_usize;

        loop {
            let ran_out_of_first = first_index >= first_size;
            let ran_out_of_second = second_index >= second_size;
            if ran_out_of_first && ran_out_of_second {
                break;
            }
            let chose_first = !ran_out_of_first
                && (ran_out_of_second || first[first_index] < second[second_index] + SHAPE_EPSILON);
            if chose_first {
                first_index += 1;
                if can_skip_first && (second_index == 0 || ran_out_of_second) {
                    continue;
                }
            } else {
                second_index += 1;
                if can_skip_second && (first_index == 0 || ran_out_of_first) {
                    continue;
                }
            }
            let cur_first = first_index as isize - 1;
            let cur_second = second_index as isize - 1;
            let next_value = if chose_first {
                first[cur_first as usize]
            } else {
                second[cur_second as usize]
            };
            // Matches JVM `!(lastValue >= nextValue - 1e-7)` (NaN enters `if` on first point).
            if last_value.is_nan() || last_value < next_value - SHAPE_EPSILON {
                first_indices.push(cur_first);
                second_indices.push(cur_second);
                result.push(next_value);
                last_value = next_value;
            } else if let (Some(lf), Some(ls)) =
                (first_indices.last_mut(), second_indices.last_mut())
            {
                *lf = cur_first;
                *ls = cur_second;
            }
        }
        if result.len() <= 1 {
            result.clear();
            result.push(0.0);
        }
        Self {
            result,
            first_indices,
            second_indices,
        }
    }

    #[inline]
    fn interval_count(&self) -> usize {
        self.result.len().saturating_sub(1)
    }
}

#[derive(Debug, Clone)]
struct VoxelShape {
    xs: Vec<f64>,
    ys: Vec<f64>,
    zs: Vec<f64>,
    nx: usize,
    ny: usize,
    nz: usize,
    bits: Vec<u64>,
    x_min: usize,
    y_min: usize,
    z_min: usize,
    x_max: usize,
    y_max: usize,
    z_max: usize,
}

impl VoxelShape {
    fn empty() -> Self {
        Self {
            xs: vec![0.0],
            ys: vec![0.0],
            zs: vec![0.0],
            nx: 0,
            ny: 0,
            nz: 0,
            bits: Vec::new(),
            x_min: 0,
            y_min: 0,
            z_min: 0,
            x_max: 0,
            y_max: 0,
            z_max: 0,
        }
    }

    fn from_aabb(min_x: f64, min_y: f64, min_z: f64, max_x: f64, max_y: f64, max_z: f64) -> Self {
        if max_x - min_x < SHAPE_EPSILON
            || max_y - min_y < SHAPE_EPSILON
            || max_z - min_z < SHAPE_EPSILON
        {
            return Self::empty();
        }
        Self {
            xs: vec![min_x, max_x],
            ys: vec![min_y, max_y],
            zs: vec![min_z, max_z],
            nx: 1,
            ny: 1,
            nz: 1,
            bits: vec![1_u64],
            x_min: 0,
            y_min: 0,
            z_min: 0,
            x_max: 1,
            y_max: 1,
            z_max: 1,
        }
    }

    #[cfg(test)]
    #[inline]
    fn from_bounding_box(bb: BoundingBox) -> Self {
        Self::from_aabb(
            f64::from(bb.min_x),
            f64::from(bb.min_y),
            f64::from(bb.min_z),
            f64::from(bb.max_x + 1),
            f64::from(bb.max_y + 1),
            f64::from(bb.max_z + 1),
        )
    }

    #[cfg(test)]
    #[inline]
    fn from_deflated_bounding_box(bb: BoundingBox, deflate: f64) -> Self {
        Self::from_aabb(
            f64::from(bb.min_x) + deflate,
            f64::from(bb.min_y) + deflate,
            f64::from(bb.min_z) + deflate,
            f64::from(bb.max_x + 1) - deflate,
            f64::from(bb.max_y + 1) - deflate,
            f64::from(bb.max_z + 1) - deflate,
        )
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.bits.iter().all(|&w| w == 0)
    }

    #[inline]
    fn min_coord(&self, axis: usize) -> f64 {
        match axis {
            0 => {
                if self.x_min >= self.nx {
                    f64::INFINITY
                } else {
                    self.xs[self.x_min]
                }
            }
            1 => {
                if self.y_min >= self.ny {
                    f64::INFINITY
                } else {
                    self.ys[self.y_min]
                }
            }
            _ => {
                if self.z_min >= self.nz {
                    f64::INFINITY
                } else {
                    self.zs[self.z_min]
                }
            }
        }
    }

    #[inline]
    fn max_coord(&self, axis: usize) -> f64 {
        match axis {
            0 => {
                if self.x_max == 0 {
                    f64::NEG_INFINITY
                } else {
                    self.xs[self.x_max]
                }
            }
            1 => {
                if self.y_max == 0 {
                    f64::NEG_INFINITY
                } else {
                    self.ys[self.y_max]
                }
            }
            _ => {
                if self.z_max == 0 {
                    f64::NEG_INFINITY
                } else {
                    self.zs[self.z_max]
                }
            }
        }
    }

    #[inline]
    fn is_full(&self, x: usize, y: usize, z: usize) -> bool {
        let idx = (x * self.ny + y) * self.nz + z;
        (self.bits[idx >> 6] & (1_u64 << (idx & 63))) != 0
    }

    #[inline]
    fn is_full_wide(&self, x: isize, y: isize, z: isize) -> bool {
        if x < 0 || y < 0 || z < 0 {
            return false;
        }
        let (xu, yu, zu) = (x as usize, y as usize, z as usize);
        xu < self.nx && yu < self.ny && zu < self.nz && self.is_full(xu, yu, zu)
    }

    #[inline]
    fn set_full(&mut self, x: usize, y: usize, z: usize) {
        let idx = (x * self.ny + y) * self.nz + z;
        self.bits[idx >> 6] |= 1_u64 << (idx & 63);
    }

    fn join_unoptimized(first: &Self, second: &Self, op: ShapeBooleanOp) -> Self {
        let first_only_matters = op.apply(true, false);
        let second_only_matters = op.apply(false, true);
        if first.is_empty() {
            return if second_only_matters {
                second.clone()
            } else {
                Self::empty()
            };
        }
        if second.is_empty() {
            return if first_only_matters {
                first.clone()
            } else {
                Self::empty()
            };
        }

        let x_merger = IndirectMerger::new(
            &first.xs,
            &second.xs,
            first_only_matters,
            second_only_matters,
        );
        let y_merger = IndirectMerger::new(
            &first.ys,
            &second.ys,
            first_only_matters,
            second_only_matters,
        );
        let z_merger = IndirectMerger::new(
            &first.zs,
            &second.zs,
            first_only_matters,
            second_only_matters,
        );

        let nx = x_merger.interval_count();
        let ny = y_merger.interval_count();
        let nz = z_merger.interval_count();
        if nx == 0 || ny == 0 || nz == 0 {
            return Self::empty();
        }
        let total_bits = nx * ny * nz;
        let mut out = Self {
            xs: x_merger.result,
            ys: y_merger.result,
            zs: z_merger.result,
            nx,
            ny,
            nz,
            bits: vec![0_u64; total_bits.div_ceil(64)],
            x_min: nx,
            y_min: ny,
            z_min: nz,
            x_max: 0,
            y_max: 0,
            z_max: 0,
        };

        let mut min_x = usize::MAX;
        let mut min_y = usize::MAX;
        let mut min_z = usize::MAX;
        let mut max_x_p1 = 0_usize;
        let mut max_y_p1 = 0_usize;
        let mut max_z_p1 = 0_usize;

        for xi in 0..nx {
            let x1 = x_merger.first_indices[xi];
            let x2 = x_merger.second_indices[xi];
            let mut updated_slice = false;
            for yi in 0..ny {
                let y1 = y_merger.first_indices[yi];
                let y2 = y_merger.second_indices[yi];
                let mut updated_col = false;
                for zi in 0..nz {
                    let z1 = z_merger.first_indices[zi];
                    let z2 = z_merger.second_indices[zi];
                    if op.apply(
                        first.is_full_wide(x1, y1, z1),
                        second.is_full_wide(x2, y2, z2),
                    ) {
                        out.set_full(xi, yi, zi);
                        min_z = min_z.min(zi);
                        max_z_p1 = max_z_p1.max(zi + 1);
                        updated_col = true;
                    }
                }
                if updated_col {
                    min_y = min_y.min(yi);
                    max_y_p1 = max_y_p1.max(yi + 1);
                    updated_slice = true;
                }
            }
            if updated_slice {
                min_x = min_x.min(xi);
                max_x_p1 = max_x_p1.max(xi + 1);
            }
        }
        if max_x_p1 == 0 {
            return Self::empty();
        }
        out.x_min = min_x;
        out.y_min = min_y;
        out.z_min = min_z;
        out.x_max = max_x_p1;
        out.y_max = max_y_p1;
        out.z_max = max_z_p1;
        out
    }

    fn join_is_not_empty(first: &Self, second: &Self, op: ShapeBooleanOp) -> bool {
        let first_empty = first.is_empty();
        let second_empty = second.is_empty();
        if first_empty || second_empty {
            return op.apply(!first_empty, !second_empty);
        }
        let first_only_matters = op.apply(true, false);
        let second_only_matters = op.apply(false, true);
        for axis in 0..3 {
            if first.max_coord(axis) < second.min_coord(axis) - SHAPE_EPSILON
                || second.max_coord(axis) < first.min_coord(axis) - SHAPE_EPSILON
            {
                return first_only_matters || second_only_matters;
            }
        }
        let x_merger = IndirectMerger::new(
            &first.xs,
            &second.xs,
            first_only_matters,
            second_only_matters,
        );
        let y_merger = IndirectMerger::new(
            &first.ys,
            &second.ys,
            first_only_matters,
            second_only_matters,
        );
        let z_merger = IndirectMerger::new(
            &first.zs,
            &second.zs,
            first_only_matters,
            second_only_matters,
        );
        let nx = x_merger.interval_count();
        let ny = y_merger.interval_count();
        let nz = z_merger.interval_count();
        for xi in 0..nx {
            let x1 = x_merger.first_indices[xi];
            let x2 = x_merger.second_indices[xi];
            for yi in 0..ny {
                let y1 = y_merger.first_indices[yi];
                let y2 = y_merger.second_indices[yi];
                for zi in 0..nz {
                    let z1 = z_merger.first_indices[zi];
                    let z2 = z_merger.second_indices[zi];
                    if op.apply(
                        first.is_full_wide(x1, y1, z1),
                        second.is_full_wide(x2, y2, z2),
                    ) {
                        return true;
                    }
                }
            }
        }
        false
    }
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

#[inline]
fn eval_clamped_linear(
    dist: i32,
    min_chance: f32,
    max_chance: f32,
    min_dist: i32,
    max_dist: i32,
    rng: &mut LegacyRandomSource,
) -> bool {
    let t = if max_dist == min_dist {
        0.0
    } else {
        (dist - min_dist) as f32 / (max_dist - min_dist) as f32
    };
    let chance = if t < 0.0 {
        min_chance
    } else if t > 1.0 {
        max_chance
    } else {
        min_chance + t * (max_chance - min_chance)
    };
    rng.next_float() <= chance
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockIgnoreMode {
    StructureBlock,
    Air,
    StructureAndAir,
    Blocks(&'static [BlockId]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RulePosPredicate {
    AlwaysTrue,
    Linear {
        min_chance: f32,
        max_chance: f32,
        min_dist: i32,
        max_dist: i32,
    },
    AxisAlignedLinear {
        min_chance: f32,
        max_chance: f32,
        min_dist: i32,
        max_dist: i32,
        axis: u8,
    },
}

impl RulePosPredicate {
    pub fn test(
        self,
        world_pos: [i32; 3],
        ref_pos: [i32; 3],
        rng: &mut LegacyRandomSource,
    ) -> bool {
        match self {
            Self::AlwaysTrue => true,
            Self::Linear {
                min_chance,
                max_chance,
                min_dist,
                max_dist,
            } => {
                let dist = (world_pos[0] - ref_pos[0]).abs()
                    + (world_pos[1] - ref_pos[1]).abs()
                    + (world_pos[2] - ref_pos[2]).abs();
                eval_clamped_linear(dist, min_chance, max_chance, min_dist, max_dist, rng)
            }
            Self::AxisAlignedLinear {
                min_chance,
                max_chance,
                min_dist,
                max_dist,
                axis,
            } => {
                let dist = match axis {
                    0 => (world_pos[0] - ref_pos[0]).abs(),
                    1 => (world_pos[1] - ref_pos[1]).abs(),
                    _ => (world_pos[2] - ref_pos[2]).abs(),
                };
                eval_clamped_linear(dist, min_chance, max_chance, min_dist, max_dist, rng)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticNbtValue {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    String(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleBlockEntityModifier {
    Passthrough,
    Clear,
    AppendLoot(&'static str),
    AppendStatic(Vec<(&'static str, StaticNbtValue)>),
}

#[derive(Debug, Clone)]
pub struct StructureRule {
    pub input: StaticRulePred,
    pub location: StaticLocPred,
    pub position: RulePosPredicate,
    pub output_state: VanillaBlockState,
    pub block_entity_modifier: RuleBlockEntityModifier,
}

#[derive(Debug, Clone)]
pub enum StructureProcessorKind {
    BlockIgnore(BlockIgnoreMode),
    BlockRot {
        integrity: f32,
        tag_start: u16,
        tag_len: u16,
    },
    ProtectedBlocks {
        tag_start: u16,
        tag_len: u16,
    },
    Rule(Vec<StructureRule>),
    CappedRule {
        limit: StaticIntRange,
        rules: Vec<StructureRule>,
    },
    Gravity {
        heightmap: HeightmapType,
        offset: i32,
    },
    BlockAge {
        mossiness: f32,
    },
    BlackstoneReplace,
    LavaSubmergedBlock,
    JigsawReplacement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessedBlockInfo {
    pub pos: [i32; 3],
    pub local_y: i32,
    pub state: VanillaBlockState,
    pub loot_table: Option<&'static str>,
    pub loot_seed: Option<i64>,
    pub block_entity_data: Option<Vec<(&'static str, StaticNbtValue)>>,
    pub cleared_block_entity: bool,
}

impl ProcessedBlockInfo {
    pub fn new(pos: [i32; 3], local_y: i32, state: VanillaBlockState) -> Self {
        Self {
            pos,
            local_y,
            state,
            loot_table: None,
            loot_seed: None,
            block_entity_data: None,
            cleared_block_entity: false,
        }
    }

    fn apply_be_modifier(
        &mut self,
        modifier: &RuleBlockEntityModifier,
        rng: &mut LegacyRandomSource,
    ) {
        match modifier {
            RuleBlockEntityModifier::Passthrough => {}
            RuleBlockEntityModifier::Clear => {
                self.loot_table = None;
                self.loot_seed = None;
                self.block_entity_data = Some(Vec::new());
                self.cleared_block_entity = true;
            }
            RuleBlockEntityModifier::AppendLoot(table) => {
                self.loot_table = Some(table);
                self.loot_seed = Some(rng.next_long());
                self.cleared_block_entity = false;
            }
            RuleBlockEntityModifier::AppendStatic(entries) => {
                let target = self.block_entity_data.get_or_insert_with(Vec::new);
                for (k, v) in entries {
                    if let Some(existing) = target.iter_mut().find(|(ek, _)| ek == k) {
                        existing.1 = v.clone();
                    } else {
                        target.push((*k, v.clone()));
                    }
                }
                self.cleared_block_entity = false;
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProcessedCell {
    pub pos: [i32; 3],
    pub state: VanillaBlockState,
    pub loot_table: Option<&'static str>,
}

fn should_ignore_block(mode: BlockIgnoreMode, state: VanillaBlockState) -> bool {
    let bid = blocks::state_to_block(state);
    match mode {
        BlockIgnoreMode::StructureBlock => bid == blocks::block_from_name("structure_block"),
        BlockIgnoreMode::Air => bid == blocks::block_from_name("air"),
        BlockIgnoreMode::StructureAndAir => {
            bid == blocks::block_from_name("air")
                || bid == blocks::block_from_name("structure_block")
        }
        BlockIgnoreMode::Blocks(list) => bid.is_some_and(|b| list.contains(&b)),
    }
}

fn copy_stair_slab_props(src: VanillaBlockState, mut dst: VanillaBlockState) -> VanillaBlockState {
    for prop in ["facing", "half", "type"] {
        if let Some(val) = blocks::get_property(src, prop)
            && let Some(next) = blocks::with_property(dst, prop, val)
        {
            dst = next;
        }
    }
    dst
}

fn copy_all_shared_props(src: VanillaBlockState, mut dst: VanillaBlockState) -> VanillaBlockState {
    if let Some(pairs) = blocks::unpack_properties(src) {
        for (k, v) in pairs {
            if let Some(next) = blocks::with_property(dst, k, v) {
                dst = next;
            }
        }
    }
    dst
}

fn is_shape_full_block(state: VanillaBlockState) -> bool {
    let indices = blocks::outline_shapes(state);
    if indices == [0] {
        return true;
    }
    if indices.is_empty() {
        return false;
    }
    let mut shape = VoxelShape::empty();
    for &idx in indices {
        if let Some(blocks::ShapeBox { min, max }) = blocks::shape_box(idx) {
            let b = VoxelShape::from_aabb(
                f64::from(min[0]),
                f64::from(min[1]),
                f64::from(min[2]),
                f64::from(max[0]),
                f64::from(max[1]),
                f64::from(max[2]),
            );
            shape = VoxelShape::join_unoptimized(&shape, &b, ShapeBooleanOp::Or);
        }
    }
    let unit = VoxelShape::from_aabb(0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
    !VoxelShape::join_is_not_empty(&shape, &unit, ShapeBooleanOp::NotSame)
}

fn block_age_random_facing_stairs(
    rng: &mut LegacyRandomSource,
    stair_name: &str,
) -> VanillaBlockState {
    const HORIZ: [&str; 4] = ["north", "south", "west", "east"];
    const HALVES: [&str; 2] = ["top", "bottom"];
    let dir = HORIZ[rng.next_int_bound(4).unwrap_or(0) as usize];
    let half = HALVES[rng.next_int_bound(2).unwrap_or(0) as usize];
    let base = blocks::default_state_by_name(stair_name).unwrap_or(VanillaBlockState::AIR);
    let with_f = blocks::with_property(base, "facing", dir).unwrap_or(base);
    blocks::with_property(with_f, "half", half).unwrap_or(with_f)
}

fn block_age_process_state(
    state: VanillaBlockState,
    pos: [i32; 3],
    mossiness: f32,
) -> Option<VanillaBlockState> {
    let mut rng = LegacyRandomSource::new(mth_get_seed(pos[0], pos[1], pos[2]));
    let bid = blocks::state_to_block(state)?;
    let stone_bricks = blocks::block_from_name("stone_bricks");
    let stone = blocks::block_from_name("stone");
    let chiseled = blocks::block_from_name("chiseled_stone_bricks");
    let obsidian = blocks::block_from_name("obsidian");

    let meta_name = blocks::block_meta(bid).map_or("", |m| m.name);

    if Some(bid) == stone_bricks || Some(bid) == stone || Some(bid) == chiseled {
        if rng.next_float() >= 0.5 {
            return None;
        }
        let non_mossy = [
            blocks::default_state_by_name("cracked_stone_bricks").unwrap_or(state),
            block_age_random_facing_stairs(&mut rng, "stone_brick_stairs"),
        ];
        let mossy = [
            blocks::default_state_by_name("mossy_stone_bricks").unwrap_or(state),
            block_age_random_facing_stairs(&mut rng, "mossy_stone_brick_stairs"),
        ];
        let pool = if rng.next_float() < mossiness {
            &mossy
        } else {
            &non_mossy
        };
        Some(pool[rng.next_int_bound(2).unwrap_or(0) as usize])
    } else if meta_name.ends_with("_stairs") {
        if rng.next_float() >= 0.5 {
            return None;
        }
        let non_mossy = [
            blocks::default_state_by_name("stone_slab").unwrap_or(state),
            blocks::default_state_by_name("stone_brick_slab").unwrap_or(state),
        ];
        let mossy_stairs_base =
            blocks::default_state_by_name("mossy_stone_brick_stairs").unwrap_or(state);
        let mossy = [
            copy_all_shared_props(state, mossy_stairs_base),
            blocks::default_state_by_name("mossy_stone_brick_slab").unwrap_or(state),
        ];
        let pool = if rng.next_float() < mossiness {
            &mossy
        } else {
            &non_mossy
        };
        Some(pool[rng.next_int_bound(2).unwrap_or(0) as usize])
    } else if meta_name.ends_with("_slab") {
        if rng.next_float() < mossiness {
            let base = blocks::default_state_by_name("mossy_stone_brick_slab").unwrap_or(state);
            Some(copy_all_shared_props(state, base))
        } else {
            None
        }
    } else if meta_name.ends_with("_wall") {
        if rng.next_float() < mossiness {
            let base = blocks::default_state_by_name("mossy_stone_brick_wall").unwrap_or(state);
            Some(copy_all_shared_props(state, base))
        } else {
            None
        }
    } else if Some(bid) == obsidian {
        if rng.next_float() < 0.15 {
            blocks::default_state_by_name("crying_obsidian")
        } else {
            None
        }
    } else {
        None
    }
}

fn blackstone_replacement_for_block(name: &str) -> Option<&'static str> {
    match name {
        "cobblestone" | "mossy_cobblestone" => Some("blackstone"),
        "stone" => Some("polished_blackstone"),
        "stone_bricks" | "mossy_stone_bricks" => Some("polished_blackstone_bricks"),
        "cobblestone_stairs" | "mossy_cobblestone_stairs" => Some("blackstone_stairs"),
        "stone_stairs" => Some("polished_blackstone_stairs"),
        "stone_brick_stairs" | "mossy_stone_brick_stairs" => {
            Some("polished_blackstone_brick_stairs")
        }
        "cobblestone_slab" | "mossy_cobblestone_slab" => Some("blackstone_slab"),
        "smooth_stone_slab" | "stone_slab" => Some("polished_blackstone_slab"),
        "stone_brick_slab" | "mossy_stone_brick_slab" => Some("polished_blackstone_brick_slab"),
        "stone_brick_wall" | "mossy_stone_brick_wall" => Some("polished_blackstone_brick_wall"),
        "cobblestone_wall" | "mossy_cobblestone_wall" => Some("blackstone_wall"),
        "chiseled_stone_bricks" => Some("chiseled_polished_blackstone"),
        "cracked_stone_bricks" => Some("cracked_polished_blackstone_bricks"),
        "iron_bars" => Some("iron_chain"),
        _ => None,
    }
}

fn blackstone_replace_state(state: VanillaBlockState) -> VanillaBlockState {
    let Some(bid) = blocks::state_to_block(state) else {
        return state;
    };
    let Some(meta) = blocks::block_meta(bid) else {
        return state;
    };
    let Some(replacement) = blackstone_replacement_for_block(meta.name) else {
        return state;
    };
    let Some(base) = blocks::default_state_by_name(replacement) else {
        return state;
    };
    copy_stair_slab_props(state, base)
}

pub fn apply_gravity_processor(
    heightmap: HeightmapType,
    offset: i32,
    cells: &mut [ProcessedBlockInfo],
    height_get: &impl Fn(HeightmapType, i32, i32) -> Option<i32>,
) {
    for cell in cells.iter_mut() {
        if let Some(h) = height_get(heightmap, cell.pos[0], cell.pos[2]) {
            cell.pos[1] = h + offset + cell.local_y;
        }
    }
}

pub fn apply_block_age_processor(mossiness: f32, cells: &mut [ProcessedBlockInfo]) {
    for cell in cells.iter_mut() {
        if let Some(next) = block_age_process_state(cell.state, cell.pos, mossiness) {
            cell.state = next;
        }
    }
}

pub fn apply_blackstone_replace_processor(cells: &mut [ProcessedBlockInfo]) {
    for cell in cells.iter_mut() {
        cell.state = blackstone_replace_state(cell.state);
    }
}

pub fn apply_lava_submerged_processor(
    cells: &mut [ProcessedBlockInfo],
    world_get: &impl Fn(i32, i32, i32) -> VanillaBlockState,
) {
    let Some(lava_id) = blocks::block_from_name("lava") else {
        return;
    };
    let lava_default = blocks::default_state(lava_id).unwrap_or(VanillaBlockState::AIR);
    for cell in cells.iter_mut() {
        let existing = world_get(cell.pos[0], cell.pos[1], cell.pos[2]);
        if blocks::state_to_block(existing) == Some(lava_id) && !is_shape_full_block(cell.state) {
            cell.state = lava_default;
        }
    }
}

pub fn apply_block_ignore_processor(mode: BlockIgnoreMode, cells: &mut Vec<ProcessedBlockInfo>) {
    cells.retain(|cell| !should_ignore_block(mode, cell.state));
}

pub fn apply_structure_processors(
    processors: &[StructureProcessorKind],
    seed: i64,
    ref_pos: [i32; 3],
    cells: &mut Vec<ProcessedBlockInfo>,
    world_get: impl Fn(i32, i32, i32) -> VanillaBlockState,
    height_get: impl Fn(HeightmapType, i32, i32) -> Option<i32>,
) {
    process_cells(
        processors,
        seed,
        ref_pos,
        cells,
        world_get,
        height_get,
        |pos| LegacyRandomSource::new(mth_get_seed(pos[0], pos[1], pos[2]) ^ seed).next_float(),
    );
}

fn process_cells(
    processors: &[StructureProcessorKind],
    seed: i64,
    ref_pos: [i32; 3],
    cells: &mut Vec<ProcessedBlockInfo>,
    world_get: impl Fn(i32, i32, i32) -> VanillaBlockState,
    height_get: impl Fn(HeightmapType, i32, i32) -> Option<i32>,
    mut rot_draw: impl FnMut([i32; 3]) -> f32,
) {
    for proc_item in processors {
        match proc_item {
            StructureProcessorKind::BlockIgnore(mode) => {
                apply_block_ignore_processor(*mode, cells);
            }
            StructureProcessorKind::JigsawReplacement => {
                if let Some(vs) = blocks::default_state_by_name("structure_void") {
                    cells.retain(|c| c.state != vs);
                }
            }
            StructureProcessorKind::BlockRot {
                integrity,
                tag_start,
                tag_len,
            } => {
                let integrity = *integrity;
                let tag_start = *tag_start;
                let tag_len = *tag_len;
                cells.retain(|cell| {
                    let eligible =
                        tag_len == 0 || tag_contains_state(tag_start, tag_len, cell.state);
                    if !eligible {
                        return true;
                    }
                    rot_draw(cell.pos) <= integrity
                });
            }
            StructureProcessorKind::ProtectedBlocks { tag_start, tag_len } => {
                let tag_start = *tag_start;
                let tag_len = *tag_len;
                cells.retain(|cell| {
                    let existing = world_get(cell.pos[0], cell.pos[1], cell.pos[2]);
                    !tag_contains_state(tag_start, tag_len, existing)
                });
            }
            StructureProcessorKind::Rule(rules) => {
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
                            && rule.position.test(cell.pos, ref_pos, &mut rng)
                        {
                            cell.state = rule.output_state;
                            cell.apply_be_modifier(&rule.block_entity_modifier, &mut rng);
                            break;
                        }
                    }
                }
            }
            StructureProcessorKind::CappedRule { limit, rules } => {
                if cells.is_empty() {
                    continue;
                }
                let mut cap_rng = LegacyRandomSource::new(
                    seed ^ mth_get_seed(ref_pos[0], ref_pos[1], ref_pos[2]),
                );
                let lim = match *limit {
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
                            && rule.position.test(cell.pos, ref_pos, &mut rng)
                        {
                            let old_state = cell.state;
                            let old_loot = cell.loot_table;
                            let old_be = cell.block_entity_data.clone();
                            let old_clr = cell.cleared_block_entity;
                            cell.state = rule.output_state;
                            cell.apply_be_modifier(&rule.block_entity_modifier, &mut rng);
                            if cell.state != old_state
                                || cell.loot_table != old_loot
                                || cell.block_entity_data != old_be
                                || cell.cleared_block_entity != old_clr
                            {
                                replaced += 1;
                            }
                            break;
                        }
                    }
                }
            }
            StructureProcessorKind::Gravity { heightmap, offset } => {
                apply_gravity_processor(*heightmap, *offset, cells, &height_get);
            }
            StructureProcessorKind::BlockAge { mossiness } => {
                apply_block_age_processor(*mossiness, cells);
            }
            StructureProcessorKind::BlackstoneReplace => {
                apply_blackstone_replace_processor(cells);
            }
            StructureProcessorKind::LavaSubmergedBlock => {
                apply_lava_submerged_processor(cells, &world_get);
            }
        }
    }
}

pub fn apply_processor_list(
    list_id: ProcessorListId,
    seed: i64,
    ref_pos: [i32; 3],
    cells: &mut Vec<ProcessedCell>,
    world_get: impl Fn(i32, i32, i32) -> VanillaBlockState,
) {
    process_template(list_id, seed, ref_pos, cells, world_get, |pos| {
        LegacyRandomSource::new(mth_get_seed(pos[0], pos[1], pos[2]) ^ seed).next_float()
    });
}

/// Fossil layers share the feature stream for block rot. Other processors
/// retain their own positional random sources.
pub(crate) fn apply_feature_processor_list(
    list_id: ProcessorListId,
    seed: i64,
    rng: &mut crate::vanilla_features::WorldgenRandom,
    ref_pos: [i32; 3],
    cells: &mut Vec<ProcessedCell>,
    world_get: impl Fn(i32, i32, i32) -> VanillaBlockState,
) {
    process_template(list_id, seed, ref_pos, cells, world_get, |_| {
        rng.next_float()
    });
}

fn process_template(
    list_id: ProcessorListId,
    seed: i64,
    ref_pos: [i32; 3],
    cells: &mut Vec<ProcessedCell>,
    world_get: impl Fn(i32, i32, i32) -> VanillaBlockState,
    rot_draw: impl FnMut([i32; 3]) -> f32,
) {
    let procs = static_processor_list_to_runtime(list_id);
    if procs.is_empty() {
        return;
    }
    let mut infos: Vec<ProcessedBlockInfo> = cells
        .iter()
        .map(|c| {
            let mut info = ProcessedBlockInfo::new(c.pos, c.pos[1] - ref_pos[1], c.state);
            info.loot_table = c.loot_table;
            info
        })
        .collect();
    process_cells(
        &procs,
        seed,
        ref_pos,
        &mut infos,
        world_get,
        |_, _, _| None,
        rot_draw,
    );
    cells.clear();
    cells.extend(infos.into_iter().map(|info| ProcessedCell {
        pos: info.pos,
        state: info.state,
        loot_table: info.loot_table,
    }));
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
    List {
        sub_pieces: Vec<StructurePiece>,
        bounding_box: BoundingBox,
        projection: Projection,
        ground_level_delta: i32,
        junctions: Vec<JigsawJunction>,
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
            | Self::List { bounding_box, .. }
            | Self::Procedural { bounding_box, .. } => *bounding_box,
        }
    }

    #[inline]
    pub const fn projection(&self) -> Projection {
        match self {
            Self::Template { projection, .. }
            | Self::Feature { projection, .. }
            | Self::List { projection, .. } => *projection,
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
            | Self::List {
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
            Self::List {
                sub_pieces,
                bounding_box,
                junctions,
                ..
            } => {
                for sub in sub_pieces {
                    sub.move_by(dx, dy, dz);
                }
                *bounding_box = bounding_box.moved(dx, dy, dz);
                for j in junctions {
                    j.source_x += dx;
                    j.source_ground_y += dy;
                    j.source_z += dz;
                }
            }
            Self::Procedural { bounding_box, .. } => {
                *bounding_box = bounding_box.moved(dx, dy, dz);
            }
        }
    }

    fn add_junction(&mut self, junction: JigsawJunction) {
        match self {
            Self::Template { junctions, .. } | Self::List { junctions, .. } => {
                junctions.push(junction);
            }
            Self::Feature { .. } | Self::Procedural { .. } => {}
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

    pub fn place_structure_start_with_rng(
        &self,
        world_seed: i64,
        clip: BoundingBox,
        sink: &mut dyn StructureBlockSink,
        rng: &mut WorldgenRandom,
    ) {
        place_structure_start_with_rng(self, world_seed, clip, sink, rng);
    }
}

fn step_structure_tables() -> &'static [Vec<StructureId>; GenerationStep::COUNT] {
    static TABLES: OnceLock<[Vec<StructureId>; GenerationStep::COUNT]> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut tables: [Vec<StructureId>; GenerationStep::COUNT] =
            std::array::from_fn(|_| Vec::new());
        for (i, st) in STRUCTURES.iter().enumerate().take(STRUCTURE_COUNT) {
            let step_idx = st.step as usize;
            if let Some(bucket) = tables.get_mut(step_idx) {
                bucket.push(StructureId(i as u8));
            }
        }
        tables
    })
}

/// Returns the `StructureId`s registered for `step` in MC 26.3 `Registries.STRUCTURE` order
/// (matching `ChunkGenerator.applyBiomeDecoration` `structuresByStep`, `ChunkGenerator.java:354-395`).
pub fn structures_for_step(step: GenerationStep) -> &'static [StructureId] {
    step_structure_tables()
        .get(step as usize)
        .map_or(&[], Vec::as_slice)
}

/// Returns `(step_index, struct_index_within_step)` for `id`, matching `rng.set_feature_seed(deco_seed, struct_idx, step)`.
pub fn structure_step_and_index(id: StructureId) -> Option<(usize, usize)> {
    let st = STRUCTURES.get(usize::from(id.0))?;
    let step_idx = st.step as usize;
    let bucket = step_structure_tables().get(step_idx)?;
    let struct_idx = bucket.iter().position(|&sid| sid == id)?;
    Some((step_idx, struct_idx))
}

#[inline]
pub fn structure_step(id: StructureId) -> Option<GenerationStep> {
    STRUCTURES.get(usize::from(id.0)).map(|st| st.step)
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
                }
                | StructurePiece::List {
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
            // MC 26.3 decompiled `Beardifier.java:164,217` declares `int dx;` twice
            // in the same method scope (a Fernflower local-variable-name collision
            // for `dz`), so vanilla bytecode passes `(dx, dy, dz, dy)` here.
            let dx = bx - j.source_x;
            let dy = by - j.source_ground_y;
            let dz = bz - j.source_z;
            val += get_beard_contribution(dx, dy, dz, dy) * 0.4;
        }
        val
    }
}

impl DensityFieldHook for Beardifier {
    fn has_beardifier(&self) -> bool {
        self.affected_box.is_some()
    }

    fn beardifier_bounds(&self) -> (i32, i32) {
        self.affected_box.map_or((0, -1), |b| (b.min_y, b.max_y))
    }

    fn beardifier_column(&self, x: i32, min_y: i32, z: i32, out: &mut [f32]) {
        out.fill(0.0);
        if out.is_empty() {
            return;
        }
        let Some(bb) = self.affected_box else {
            return;
        };
        if !(bb.min_x..=bb.max_x).contains(&x) || !(bb.min_z..=bb.max_z).contains(&z) {
            return;
        }
        // Intersect each piece's vertical support with this column once.
        // Keep the original piece/junction order for every accumulation.
        let last = min_y.saturating_add(i32::try_from(out.len()).unwrap_or(i32::MAX) - 1);
        let range = |lo: i32, hi: i32| lo.max(min_y).max(bb.min_y)..=hi.min(last).min(bb.max_y);
        for rigid in &self.pieces {
            let b = rigid.box_bb;
            let dx = (b.min_x - x).max(x - b.max_x).max(0);
            let dz = (b.min_z - z).max(z - b.max_z).max(0);
            if dx >= 12 || dz >= 12 {
                continue;
            }
            let ground = b.min_y + rigid.ground_level_delta;
            match rigid.adaptation {
                TerrainAdaptation::None => {}
                TerrainAdaptation::Bury => {
                    if dx < 6 && dz < 6 {
                        for y in range(ground - 11, ground + 11) {
                            let dy = (y - ground) as f32 * 0.5;
                            out[(y - min_y) as usize] +=
                                get_bury_contribution(dx as f32, dy, dz as f32);
                        }
                    }
                }
                TerrainAdaptation::Encapsulate => {
                    for y in range(b.min_y - 11, b.max_y + 11) {
                        let dy = (b.min_y - y).max(y - b.max_y).max(0);
                        out[(y - min_y) as usize] += get_bury_contribution(
                            dx as f32 * 0.5,
                            dy as f32 * 0.5,
                            dz as f32 * 0.5,
                        ) * 0.8;
                    }
                }
                TerrainAdaptation::BeardThin => {
                    for y in range(ground - 12, ground + 11) {
                        let dy = y - ground;
                        out[(y - min_y) as usize] += get_beard_contribution(dx, dy, dz, dy) * 0.8;
                    }
                }
                TerrainAdaptation::BeardBox => {
                    for y in range(ground - 11, b.max_y + 11) {
                        let dy = (ground - y).max(y - b.max_y).max(0);
                        out[(y - min_y) as usize] +=
                            get_beard_contribution(dx, dy, dz, y - ground) * 0.8;
                    }
                }
            }
        }
        for j in &self.junctions {
            let dx = x - j.source_x;
            let dz = z - j.source_z;
            if !(-12..12).contains(&dx) || !(-12..12).contains(&dz) {
                continue;
            }
            for y in range(j.source_ground_y - 12, j.source_ground_y + 11) {
                let dy = y - j.source_ground_y;
                out[(y - min_y) as usize] += get_beard_contribution(dx, dy, dz, dy) * 0.4;
            }
        }
    }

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
        let fallback = pool_id.unwrap_or(TemplatePoolId(124)); // minecraft:empty
        if self.map.is_empty() {
            return fallback;
        }
        if let Some(&mapped) = self.map.get(&pool_str_idx) {
            return mapped;
        }
        // A string alias takes precedence over a pool-name alias. The
        // table index is immutable, but the mapping depends on the start.
        static NAMES: [OnceLock<Option<u16>>; TEMPLATE_POOL_COUNT] =
            [const { OnceLock::new() }; TEMPLATE_POOL_COUNT];
        if let Some(slot) = pool_id.map(|id| usize::from(id.0))
            && let Some(name) = NAMES.get(slot)
            && let Some(key) = name.get_or_init(|| {
                STRING_TABLE
                    .iter()
                    .position(|&s| s == TEMPLATE_POOLS[slot].name)
                    .map(|i| i as u16)
            })
            && let Some(&mapped) = self.map.get(key)
        {
            return mapped;
        }
        fallback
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

fn element_bounding_box(
    el: StaticPoolElement,
    pos: [i32; 3],
    rot: Rotation,
) -> Option<BoundingBox> {
    match el.kind {
        StaticPoolElementKind::Empty => None,
        StaticPoolElementKind::Single { template_id, .. } => {
            if usize::from(template_id) >= TEMPLATE_COUNT {
                None
            } else {
                Some(template_bounding_box(
                    TemplateId(template_id),
                    pos,
                    rot,
                    Mirror::None,
                    [0, 0, 0],
                ))
            }
        }
        StaticPoolElementKind::Feature(_) => Some(BoundingBox::new(
            pos[0], pos[1], pos[2], pos[0], pos[1], pos[2],
        )),
        StaticPoolElementKind::List { start, len } => {
            let subs =
                &data_registries::LIST_SUB_ELEMENTS[usize::from(start)..usize::from(start + len)];
            let mut combined: Option<BoundingBox> = None;
            for &sub in subs {
                if let Some(bb) = element_bounding_box(sub, pos, rot) {
                    combined = Some(match combined {
                        None => bb,
                        Some(cur) => cur.encapsulating(bb),
                    });
                }
            }
            combined
        }
    }
}

fn empty_str_idx() -> u16 {
    static IDX: OnceLock<u16> = OnceLock::new();
    *IDX.get_or_init(|| {
        STRING_TABLE
            .iter()
            .position(|&s| s == "minecraft:empty")
            .unwrap_or(3) as u16
    })
}

fn element_jigsaws(
    el: StaticPoolElement,
    pos: [i32; 3],
    rot: Rotation,
    rng: &mut WorldgenRandom,
) -> Vec<JigsawBlockInfo> {
    match el.kind {
        StaticPoolElementKind::Empty => Vec::new(),
        StaticPoolElementKind::Single { template_id, .. } => {
            if usize::from(template_id) >= TEMPLATE_COUNT {
                Vec::new()
            } else {
                template_jigsaws(TemplateId(template_id), pos, rot, rng)
            }
        }
        StaticPoolElementKind::List { start, len } => {
            let subs =
                &data_registries::LIST_SUB_ELEMENTS[usize::from(start)..usize::from(start + len)];
            subs.first()
                .map_or_else(Vec::new, |&first| element_jigsaws(first, pos, rot, rng))
        }
        StaticPoolElementKind::Feature(_) => {
            let empty_idx = empty_str_idx();
            let empty_pool_id = template_pool_from_name("minecraft:empty");
            let base = blocks::default_state_by_name("jigsaw").unwrap_or(VanillaBlockState::AIR);
            let state = blocks::with_property(base, "orientation", "down_south").unwrap_or(base);
            vec![JigsawBlockInfo {
                pos,
                state,
                final_state: VanillaBlockState::AIR,
                pool_id: empty_pool_id,
                pool_str_idx: empty_idx,
                name_idx: empty_idx,
                target_idx: empty_idx,
                aligned_joint: false,
                placement_priority: 0,
                selection_priority: 0,
            }]
        }
    }
}

fn build_pool_element_piece(
    el: StaticPoolElement,
    pos: [i32; 3],
    rot: Rotation,
    bounding_box: BoundingBox,
    ground_level_delta: i32,
    projection: Projection,
    default_liquid: LiquidSettings,
) -> Option<StructurePiece> {
    match el.kind {
        StaticPoolElementKind::Empty => None,
        StaticPoolElementKind::Single {
            template_id,
            processor_list_id,
            legacy,
            override_liquid,
        } => {
            if usize::from(template_id) >= TEMPLATE_COUNT {
                return None;
            }
            Some(StructurePiece::Template {
                template_id: TemplateId(template_id),
                pos,
                rotation: rot,
                mirror: Mirror::None,
                pivot: [0, 0, 0],
                processor_list: ProcessorListId(processor_list_id),
                legacy,
                liquid_settings: override_liquid.unwrap_or(default_liquid),
                palette_index: 0,
                ground_level_delta,
                projection,
                bounding_box,
                junctions: Vec::new(),
                ruined_portal_props: None,
            })
        }
        StaticPoolElementKind::Feature(feature_id) => Some(StructurePiece::Feature {
            feature_id,
            pos,
            bounding_box,
            projection,
            ground_level_delta,
        }),
        StaticPoolElementKind::List { start, len } => {
            let subs =
                &data_registries::LIST_SUB_ELEMENTS[usize::from(start)..usize::from(start + len)];
            let mut sub_pieces = Vec::with_capacity(subs.len());
            for &sub in subs {
                if let Some(sub_bb) = element_bounding_box(sub, pos, rot)
                    && let Some(sub_piece) = build_pool_element_piece(
                        sub,
                        pos,
                        rot,
                        sub_bb,
                        ground_level_delta,
                        projection,
                        default_liquid,
                    )
                {
                    sub_pieces.push(sub_piece);
                }
            }
            if sub_pieces.is_empty() {
                None
            } else {
                Some(StructurePiece::List {
                    sub_pieces,
                    bounding_box,
                    projection,
                    ground_level_delta,
                    junctions: Vec::new(),
                })
            }
        }
    }
}

fn pool_max_size(pool_id: TemplatePoolId) -> i32 {
    static HEIGHTS: [OnceLock<i32>; TEMPLATE_POOL_COUNT] =
        [const { OnceLock::new() }; TEMPLATE_POOL_COUNT];
    HEIGHTS
        .get(usize::from(pool_id.0))
        .map_or(0, |slot| *slot.get_or_init(|| measure_pool(pool_id)))
}

fn measure_pool(pool_id: TemplatePoolId) -> i32 {
    let mut max_s = 0;
    for &e in pool_elements(pool_id) {
        if matches!(e.kind, StaticPoolElementKind::Empty) {
            continue;
        }
        if let Some(bb) = element_bounding_box(e, [0, 0, 0], Rotation::None) {
            max_s = max_s.max(bb.y_span());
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

// Jigsaw allocation starts with one box and only subtracts whole boxes.
// Every face is on an integer plane. Deflating a proposed piece by 0.25
// on each side still leaves a nonempty interior in *each* of its blocks.
// The deflated piece fits exactly when all its blocks are inside the
// original bounds and none intersects a previous reservation. Keep one
// record per reservation, without rebuilding the Cartesian product of
// all face coordinates. Inside attachments have their own space.
struct JigsawSpace {
    bounds: BoundingBox,
    occupied: Vec<BoundingBox>,
}

impl JigsawSpace {
    fn new(bounds: BoundingBox) -> Self {
        Self {
            bounds,
            occupied: Vec::new(),
        }
    }

    fn reserve(&mut self, piece: BoundingBox) -> bool {
        if !self.bounds.contains(piece.min_x, piece.min_y, piece.min_z)
            || !self.bounds.contains(piece.max_x, piece.max_y, piece.max_z)
            || self.occupied.iter().any(|b| b.intersects(piece))
        {
            return false;
        }
        self.occupied.push(piece);
        true
    }
}

struct JigsawCenterState {
    aliases: PoolAliasLookup,
    empty_pool_id: TemplatePoolId,
    center_el: StaticPoolElement,
    center_rot: Rotation,
    final_center_pos: [i32; 3],
    center_bb: BoundingBox,
    center_x: i32,
    center_y: i32,
    center_z: i32,
    stub_pos: [i32; 3],
}

#[allow(clippy::too_many_arguments)]
fn prepare_jigsaw_center(
    cfg: &StaticJigsawConfig,
    world_seed: i64,
    chunk_pos: ChunkPos,
    rng: &mut WorldgenRandom,
    min_y: i32,
    gen_height: i32,
    sea_level: i32,
    height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
    column_biome_ok: Option<&mut dyn FnMut(i32, i32) -> bool>,
) -> Option<JigsawCenterState> {
    let start_h = eval_height_provider(cfg.start_height, rng, min_y, gen_height, sea_level);
    let start_pos = [chunk_pos.x << 4, start_h, chunk_pos.z << 4];
    let aliases = PoolAliasLookup::from_config(cfg, world_seed, start_pos);

    let empty_pool_id = template_pool_from_name("minecraft:empty").unwrap_or(TemplatePoolId(124));
    let start_pool = aliases.lookup(Some(TemplatePoolId(cfg.start_pool)), 0);
    let center_el = random_pool_element(start_pool, rng)?;
    if matches!(center_el.kind, StaticPoolElementKind::Empty) {
        return None;
    }
    let center_rot = Rotation::random(rng);

    let anchored_pos = if cfg.has_start_jigsaw {
        let jigs = element_jigsaws(center_el, start_pos, center_rot, rng);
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

    let mut center_bb = element_bounding_box(center_el, adjusted_pos, center_rot)?;
    let center_x = (center_bb.max_x + center_bb.min_x) / 2;
    let center_z = (center_bb.max_z + center_bb.min_z) / 2;
    let bottom_y = if let Some(hm) = cfg.project_to_heightmap {
        if let Some(check_col) = column_biome_ok
            && !check_col(center_x, center_z)
        {
            return None;
        }
        start_pos[1] + height_fn(center_x, center_z, hm)
    } else {
        adjusted_pos[1]
    };
    // StructurePoolElement.getGroundLevelDelta() == 1
    let old_ground_y = center_bb.min_y + 1;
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
    Some(JigsawCenterState {
        aliases,
        empty_pool_id,
        center_el,
        center_rot,
        final_center_pos,
        center_bb,
        center_x,
        center_y,
        center_z,
        stub_pos: [center_x, center_y, center_z],
    })
}

#[allow(clippy::too_many_arguments)]
fn expand_jigsaw_children(
    cfg: &StaticJigsawConfig,
    center: JigsawCenterState,
    rng: &mut WorldgenRandom,
    min_y: i32,
    gen_height: i32,
    height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
) -> Option<Vec<StructurePiece>> {
    let center_piece = build_pool_element_piece(
        center.center_el,
        center.final_center_pos,
        center.center_rot,
        center.center_bb,
        1,
        center.center_el.projection,
        cfg.liquid_settings,
    )?;

    let mut pieces = vec![center_piece];
    if cfg.size == 0 {
        return Some(pieces);
    }

    let mut piece_meta: Vec<(StaticPoolElement, [i32; 3], Rotation)> =
        vec![(center.center_el, center.final_center_pos, center.center_rot)];

    let max_world_y_p1 = min_y + gen_height;
    let bounds = BoundingBox::new(
        center.center_x - cfg.max_dist_h,
        (center.center_y - cfg.max_dist_v).max(min_y + cfg.dimension_padding),
        center.center_z - cfg.max_dist_h,
        center.center_x + cfg.max_dist_h,
        (center.center_y + cfg.max_dist_v).min(max_world_y_p1 - cfg.dimension_padding - 1),
        center.center_z + cfg.max_dist_h,
    );
    let mut outer = JigsawSpace::new(bounds);
    // The center can extend past the allowed expansion volume.
    outer.occupied.push(center.center_bb);
    let mut free_shapes = vec![outer];
    let mut queue: BinaryHeap<PendingJigsawNode> = BinaryHeap::new();
    let mut seq = 0_usize;
    queue.push(PendingJigsawNode {
        priority: 0,
        seq,
        piece_idx: 0,
        depth: 0,
        free_idx: 0,
    });

    let aliases = &center.aliases;
    let empty_pool_id = center.empty_pool_id;

    while let Some(node) = queue.pop() {
        let (src_el, src_pos, src_rot) = piece_meta[node.piece_idx];
        let src_bb = pieces[node.piece_idx].bounding_box();
        let src_proj = pieces[node.piece_idx].projection();
        let src_gld = pieces[node.piece_idx].ground_level_delta();
        let src_rigid = src_proj == Projection::Rigid;
        let mut source_free_idx: Option<usize> = None;

        let src_jigsaws = element_jigsaws(src_el, src_pos, src_rot, rng);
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
                    let idx = free_shapes.len();
                    free_shapes.push(JigsawSpace::new(src_bb));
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
                for tgt_rot in Rotation::shuffled(rng) {
                    let tgt_jigsaws = element_jigsaws(cand_el, [0, 0, 0], tgt_rot, rng);
                    let mut compatible = tgt_jigsaws
                        .iter()
                        .filter(|j| src_j.can_attach(j))
                        .peekable();
                    if compatible.peek().is_none() {
                        continue;
                    }
                    let Some(hack_bb) = element_bounding_box(cand_el, [0, 0, 0], tgt_rot) else {
                        continue;
                    };
                    let expand_to = if cfg.use_expansion_hack && hack_bb.y_span() <= 16 {
                        let mut mx = 0;
                        for tj in &tgt_jigsaws {
                            let s = tj.front_step();
                            let adj = [tj.pos[0] + s[0], tj.pos[1] + s[1], tj.pos[2] + s[2]];
                            if hack_bb.contains(adj[0], adj[1], adj[2]) {
                                let cp = aliases.lookup(tj.pool_id, tj.pool_str_idx);
                                let fb = TEMPLATE_POOLS
                                    .get(usize::from(cp.0))
                                    .map(|p| TemplatePoolId(p.fallback));
                                let cp_size = pool_max_size(cp);
                                let fb_size = fb.map_or(0, pool_max_size);
                                mx = mx.max(cp_size.max(fb_size));
                            }
                        }
                        mx
                    } else {
                        0
                    };

                    for tgt_j in compatible {
                        let raw_pos = [
                            tgt_jigsaw_pos[0] - tgt_j.pos[0],
                            tgt_jigsaw_pos[1] - tgt_j.pos[1],
                            tgt_jigsaw_pos[2] - tgt_j.pos[2],
                        ];
                        let raw_bb = hack_bb.moved(raw_pos[0], raw_pos[1], raw_pos[2]);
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
                            let span = (expand_to + 1).max(tgt_bb.max_y - tgt_bb.min_y);
                            tgt_bb.max_y = tgt_bb.max_y.max(tgt_bb.min_y + span);
                        }

                        if !free_shapes[children_free_idx].reserve(tgt_bb) {
                            continue;
                        }

                        let tgt_gld = if tgt_rigid { src_gld - delta_y } else { 1 };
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

                        let Some(mut new_piece) = build_pool_element_piece(
                            cand_el,
                            tgt_pos,
                            tgt_rot,
                            tgt_bb,
                            tgt_gld,
                            cand_el.projection,
                            cfg.liquid_settings,
                        ) else {
                            continue;
                        };
                        new_piece.add_junction(tgt_junc);
                        pieces[node.piece_idx].add_junction(src_junc);

                        let new_idx = pieces.len();
                        pieces.push(new_piece);
                        piece_meta.push((cand_el, tgt_pos, tgt_rot));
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
    let center = prepare_jigsaw_center(
        cfg,
        world_seed,
        chunk_pos,
        rng,
        min_y,
        gen_height,
        sea_level,
        &mut height_fn,
        None,
    )?;
    expand_jigsaw_children(cfg, center, rng, min_y, gen_height, &mut height_fn)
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
    fn get_height(&self, _kind: HeightmapType, _x: i32, _z: i32) -> Option<i32> {
        None
    }
    fn set_block_entity_data(
        &mut self,
        _pos: [i32; 3],
        _data: &[(&'static str, StaticNbtValue)],
        _cleared: bool,
    ) {
    }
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

    #[inline]
    fn get_height(&self, kind: HeightmapType, x: i32, z: i32) -> Option<i32> {
        Some(self.region.get_height(kind, x, z))
    }

    fn world_gen_region_mut(&mut self) -> Option<&mut dyn WorldGenRegion> {
        Some(self.region)
    }
}

fn static_rule_to_runtime(rule: StaticProcessorRule) -> StructureRule {
    let position = match rule.position {
        StaticPosPred::AlwaysTrue => RulePosPredicate::AlwaysTrue,
        StaticPosPred::AxisAlignedLinear {
            min_chance_bits,
            max_chance_bits,
            min_dist,
            max_dist,
            axis,
        } => RulePosPredicate::AxisAlignedLinear {
            min_chance: f32::from_bits(min_chance_bits),
            max_chance: f32::from_bits(max_chance_bits),
            min_dist,
            max_dist,
            axis,
        },
    };
    let block_entity_modifier = if rule.append_loot_idx != 0 {
        RuleBlockEntityModifier::AppendLoot(str_by_idx(rule.append_loot_idx))
    } else {
        RuleBlockEntityModifier::Passthrough
    };
    StructureRule {
        input: rule.input,
        location: rule.location,
        position,
        output_state: VanillaBlockState(u32::from(rule.output_state)),
        block_entity_modifier,
    }
}

fn static_processor_list_to_runtime(list_id: ProcessorListId) -> Vec<StructureProcessorKind> {
    let Some(pl) = PROCESSOR_LISTS.get(usize::from(list_id.0)) else {
        return Vec::new();
    };
    let procs = &PROCESSORS[usize::from(pl.start)..usize::from(pl.start + pl.len)];
    let mut out = Vec::with_capacity(procs.len());
    for &p in procs {
        match p {
            StaticProcessor::BlockRot {
                integrity_bits,
                tag_start,
                tag_len,
            } => out.push(StructureProcessorKind::BlockRot {
                integrity: f32::from_bits(integrity_bits),
                tag_start,
                tag_len,
            }),
            StaticProcessor::ProtectedBlocks { tag_start, tag_len } => {
                out.push(StructureProcessorKind::ProtectedBlocks { tag_start, tag_len });
            }
            StaticProcessor::Rule { start, len } => {
                let rules = PROCESSOR_RULES[usize::from(start)..usize::from(start + len)]
                    .iter()
                    .copied()
                    .map(static_rule_to_runtime)
                    .collect();
                out.push(StructureProcessorKind::Rule(rules));
            }
            StaticProcessor::CappedRule { limit, start, len } => {
                let rules = PROCESSOR_RULES[usize::from(start)..usize::from(start + len)]
                    .iter()
                    .copied()
                    .map(static_rule_to_runtime)
                    .collect();
                out.push(StructureProcessorKind::CappedRule { limit, rules });
            }
        }
    }
    out
}

fn build_ruined_portal_processors(rp: RuinedPortalProps) -> Vec<StructureProcessorKind> {
    let mut procs = Vec::new();
    if !rp.air_pocket {
        procs.push(StructureProcessorKind::BlockIgnore(
            BlockIgnoreMode::StructureAndAir,
        ));
    }
    let mut rules = Vec::new();
    if let Some(gold_id) = blocks::block_from_name("gold_block") {
        rules.push(StructureRule {
            input: StaticRulePred::RandomBlockMatch {
                block_id: gold_id.0,
                probability_bits: 0.3_f32.to_bits(),
            },
            location: StaticLocPred::AlwaysTrue,
            position: RulePosPredicate::AlwaysTrue,
            output_state: VanillaBlockState::AIR,
            block_entity_modifier: RuleBlockEntityModifier::Passthrough,
        });
    }
    if let Some(lava_id) = blocks::block_from_name("lava") {
        if rp.is_cold {
            if let Some(nr) = blocks::default_state_by_name("netherrack") {
                rules.push(StructureRule {
                    input: StaticRulePred::BlockMatch(lava_id.0),
                    location: StaticLocPred::AlwaysTrue,
                    position: RulePosPredicate::AlwaysTrue,
                    output_state: nr,
                    block_entity_modifier: RuleBlockEntityModifier::Passthrough,
                });
            }
        } else if let Some(magma) = blocks::default_state_by_name("magma_block") {
            rules.push(StructureRule {
                input: StaticRulePred::RandomBlockMatch {
                    block_id: lava_id.0,
                    probability_bits: 0.2_f32.to_bits(),
                },
                location: StaticLocPred::AlwaysTrue,
                position: RulePosPredicate::AlwaysTrue,
                output_state: magma,
                block_entity_modifier: RuleBlockEntityModifier::Passthrough,
            });
        }
    }
    if !rp.is_cold
        && let Some(nr_id) = blocks::block_from_name("netherrack")
        && let Some(magma) = blocks::default_state_by_name("magma_block")
    {
        rules.push(StructureRule {
            input: StaticRulePred::RandomBlockMatch {
                block_id: nr_id.0,
                probability_bits: 0.07_f32.to_bits(),
            },
            location: StaticLocPred::AlwaysTrue,
            position: RulePosPredicate::AlwaysTrue,
            output_state: magma,
            block_entity_modifier: RuleBlockEntityModifier::Passthrough,
        });
    }
    if !rules.is_empty() {
        procs.push(StructureProcessorKind::Rule(rules));
    }
    procs.push(StructureProcessorKind::BlockAge {
        mossiness: rp.mossiness,
    });
    // Tag index 12..19 in data_registries is `minecraft:features_cannot_replace`.
    procs.push(StructureProcessorKind::ProtectedBlocks {
        tag_start: 12,
        tag_len: 7,
    });
    procs.push(StructureProcessorKind::LavaSubmergedBlock);
    if rp.replace_with_blackstone {
        procs.push(StructureProcessorKind::BlackstoneReplace);
    }
    procs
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
    place_structure_start_with_rng(start, world_seed, clip, sink, &mut rng);
}

pub fn place_structure_start_with_rng(
    start: &StructureStart,
    world_seed: i64,
    clip: BoundingBox,
    sink: &mut dyn StructureBlockSink,
    rng: &mut WorldgenRandom,
) {
    let mut rle_buf = Vec::new();
    for piece in &start.pieces {
        if !piece.bounding_box().intersects(clip) {
            continue;
        }
        place_structure_piece(piece, world_seed, clip, sink, rng, &mut rle_buf);
    }
}

fn place_structure_piece(
    piece: &StructurePiece,
    world_seed: i64,
    clip: BoundingBox,
    sink: &mut dyn StructureBlockSink,
    rng: &mut WorldgenRandom,
    rle_buf: &mut Vec<u8>,
) {
    let structure_void = blocks::block_from_name("structure_void")
        .and_then(blocks::default_state)
        .unwrap_or(VanillaBlockState::AIR);
    let jigsaw_id = blocks::block_from_name("jigsaw");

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
            projection,
            ruined_portal_props,
            ..
        } => {
            let Some(slice) = template_shard_data(*template_id) else {
                return;
            };
            decode_template_rle(&slice, rle_buf);
            let sx = usize::from(slice.entry.size[0]);
            let sy = usize::from(slice.entry.size[1]);
            let sz = usize::from(slice.entry.size[2]);
            let pal_len = usize::from(slice.entry.palette_len());
            let pal_idx =
                (*palette_index).min(usize::from(slice.entry.pal_count).saturating_sub(1));
            let pal_offset = pal_idx * pal_len;

            let mut cells: Vec<ProcessedBlockInfo> = Vec::new();
            let ignore_mode = if *legacy {
                BlockIgnoreMode::StructureAndAir
            } else {
                BlockIgnoreMode::StructureBlock
            };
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
                        if st == structure_void || should_ignore_block(ignore_mode, st) {
                            continue;
                        }
                        let bid = blocks::state_to_block(st);
                        let rel = transform_relative_pos(
                            [lx as i32, ly as i32, lz as i32],
                            *mirror,
                            *rotation,
                            *pivot,
                        );
                        let wx = pos[0] + rel[0];
                        let wy = pos[1] + rel[1];
                        let wz = pos[2] + rel[2];
                        let mut final_st = rotate_state(st, *rotation, *mirror);
                        if bid == jigsaw_id {
                            // JigsawReplacementProcessor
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
                            if final_st == structure_void {
                                continue;
                            }
                        }
                        cells.push(ProcessedBlockInfo::new([wx, wy, wz], ly as i32, final_st));
                    }
                }
            }

            let mut runtime_procs = static_processor_list_to_runtime(*processor_list);
            if *projection == Projection::TerrainMatching {
                runtime_procs.push(StructureProcessorKind::Gravity {
                    heightmap: HeightmapType::WorldSurfaceWg,
                    offset: -1,
                });
            }
            if let Some(rp) = *ruined_portal_props {
                runtime_procs.extend(build_ruined_portal_processors(rp));
            }
            if !runtime_procs.is_empty() {
                apply_structure_processors(
                    &runtime_procs,
                    world_seed,
                    *pos,
                    &mut cells,
                    |x, y, z| sink.get_block(x, y, z),
                    |hm, x, z| sink.get_height(hm, x, z),
                );
            }

            let water_id = blocks::block_from_name("water");
            for cell in &cells {
                if !clip.contains(cell.pos[0], cell.pos[1], cell.pos[2]) {
                    continue;
                }
                let mut st = cell.state;
                if *liquid_settings == LiquidSettings::ApplyWaterlogging
                    && blocks::state_to_block(sink.get_block(cell.pos[0], cell.pos[1], cell.pos[2]))
                        == water_id
                    && let Some(wl) = blocks::with_property(st, "waterlogged", "true")
                {
                    st = wl;
                }
                sink.set_block(cell.pos[0], cell.pos[1], cell.pos[2], st);
                if let Some(lt) = cell.loot_table {
                    sink.add_loot_chest(PlacedLootChestMeta {
                        pos: cell.pos,
                        loot_table: lt,
                        seed: cell.loot_seed.unwrap_or_else(|| rng.next_long()),
                    });
                }
                if cell.cleared_block_entity || cell.block_entity_data.is_some() {
                    sink.set_block_entity_data(
                        cell.pos,
                        cell.block_entity_data.as_deref().unwrap_or(&[]),
                        cell.cleared_block_entity,
                    );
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
                let ly = i32::from(m.pos[1]);
                let rel = transform_relative_pos(
                    [i32::from(m.pos[0]), ly, i32::from(m.pos[2])],
                    *mirror,
                    *rotation,
                    *pivot,
                );
                let wx = pos[0] + rel[0];
                let mut wy = pos[1] + rel[1];
                let wz = pos[2] + rel[2];
                if *projection == Projection::TerrainMatching
                    && let Some(h) = sink.get_height(HeightmapType::WorldSurfaceWg, wx, wz)
                {
                    wy = h - 1 + ly;
                }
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
                                let target_pos = if is_container(sink.get_block(wx, wy - 1, wz)) {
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
                                let oriented = blocks::with_property(chest_default, "facing", dir)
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
                                    pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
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
                                    pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
                                    entity_id: "minecraft:drowned",
                                    yaw: 0.0,
                                    pitch: 0.0,
                                    item: None,
                                    persistent: true,
                                });
                            }
                            "Mage" => {
                                sink.add_entity(PlacedEntityMeta {
                                    pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
                                    entity_id: "minecraft:evoker",
                                    yaw: 0.0,
                                    pitch: 0.0,
                                    item: None,
                                    persistent: true,
                                });
                            }
                            "Warrior" => {
                                sink.add_entity(PlacedEntityMeta {
                                    pos: [f64::from(wx) + 0.5, f64::from(wy), f64::from(wz) + 0.5],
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
                let _ = place_named_placed_feature(*feature_id, region, rng, *pos);
            }
        }
        StructurePiece::List { sub_pieces, .. } => {
            for sub in sub_pieces {
                place_structure_piece(sub, world_seed, clip, sink, rng, rle_buf);
            }
        }
        StructurePiece::Procedural {
            bounding_box,
            kind,
            rotation,
            ..
        } => {
            dedicated::place_procedural_piece(*kind, *bounding_box, *rotation, clip, rng, sink);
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
    // A 17×17 query usually visits empty sources. Remember negative
    // results by full position while the normal FIFO still owns them.
    empty_starts: Vec<Option<ChunkPos>>,
}

impl StructurePlanner {
    pub(crate) fn without_cache(&self) -> Self {
        Self {
            dimension: self.dimension,
            seed: self.seed,
            stronghold_rings: self.stronghold_rings.clone(),
            empty_starts: Vec::new(),
            starts_cache: BTreeMap::new(),
            starts_order: VecDeque::new(),
        }
    }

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
            empty_starts: Vec::new(),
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
        self.starts_at_source_chunk_with_column(
            source_chunk,
            biome_fn,
            height_fn,
            None::<&mut fn(i32, i32, i32) -> bool>,
        )
    }

    fn source_slot(pos: ChunkPos) -> usize {
        ((pos.x & 63) + 64 * (pos.z & 63)) as usize
    }

    pub fn starts_at_source_chunk_with_column<FBiome, FHeight, FCol>(
        &mut self,
        source_chunk: ChunkPos,
        biome_fn: &mut FBiome,
        height_fn: &mut FHeight,
        column_is_solid: Option<&mut FCol>,
    ) -> &[StructureStart]
    where
        FBiome: FnMut(i32, i32, i32) -> BiomeId,
        FHeight: FnMut(i32, i32, HeightmapType) -> i32,
        FCol: FnMut(i32, i32, i32) -> bool,
    {
        if !self.starts_cache.contains_key(&source_chunk) {
            #[cfg(test)]
            let time_str_compute = std::time::Instant::now();
            let built = self.compute_starts_at_source_chunk(
                source_chunk,
                biome_fn,
                height_fn,
                column_is_solid,
            );
            #[cfg(test)]
            crate::vanilla_generator::record(79, time_str_compute);
            while self.starts_order.len() >= MAX_STRUCTURE_STARTS_CACHE {
                if let Some(old) = self.starts_order.pop_front() {
                    self.starts_cache.remove(&old);
                    if let Some(slot) = self.empty_starts.get_mut(Self::source_slot(old))
                        && *slot == Some(old)
                    {
                        *slot = None;
                    }
                }
            }
            if built.is_empty() {
                if self.empty_starts.is_empty() {
                    self.empty_starts.resize(64 * 64, None);
                }
                self.empty_starts[Self::source_slot(source_chunk)] = Some(source_chunk);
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
        self.starts_affecting_chunk_with_column(
            target_chunk,
            biome_fn,
            height_fn,
            None::<&mut fn(i32, i32, i32) -> bool>,
        )
    }

    pub fn starts_affecting_chunk_with_column<FBiome, FHeight, FCol>(
        &mut self,
        target_chunk: ChunkPos,
        biome_fn: &mut FBiome,
        height_fn: &mut FHeight,
        mut column_is_solid: Option<&mut FCol>,
    ) -> Vec<StructureStart>
    where
        FBiome: FnMut(i32, i32, i32) -> BiomeId,
        FHeight: FnMut(i32, i32, HeightmapType) -> i32,
        FCol: FnMut(i32, i32, i32) -> bool,
    {
        let mut out = Vec::new();
        for dz in -STRUCTURE_READ_HORIZON_CHUNKS..=STRUCTURE_READ_HORIZON_CHUNKS {
            for dx in -STRUCTURE_READ_HORIZON_CHUNKS..=STRUCTURE_READ_HORIZON_CHUNKS {
                let src = ChunkPos {
                    x: target_chunk.x + dx,
                    z: target_chunk.z + dz,
                };
                if self.empty_starts.get(Self::source_slot(src)) == Some(&Some(src)) {
                    continue;
                }
                for start in self.starts_at_source_chunk_with_column(
                    src,
                    biome_fn,
                    height_fn,
                    column_is_solid.as_deref_mut(),
                ) {
                    if start.bounding_box.is_close_to_chunk(target_chunk, 12) {
                        out.push(start.clone());
                    }
                }
            }
        }
        out
    }

    fn compute_starts_at_source_chunk<FCol>(
        &self,
        chunk: ChunkPos,
        biome_fn: &mut impl FnMut(i32, i32, i32) -> BiomeId,
        height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
        mut column_is_solid: Option<&mut FCol>,
    ) -> Vec<StructureStart>
    where
        FCol: FnMut(i32, i32, i32) -> bool,
    {
        let mut out = Vec::new();
        let geo = self.dimension.geometry();
        let max_y = geo.max_y() - 1;
        let (min_y, gen_height, sea_level) = match self.dimension {
            DimensionId::Overworld => (-64, 384, 63),
            DimensionId::Nether => (0, 128, 32),
            DimensionId::End => (0, 128, 0),
        };

        for (set_idx, ss) in STRUCTURE_SETS.iter().enumerate().take(STRUCTURE_SET_COUNT) {
            if !self.is_placement_chunk_for_set(set_idx, chunk) {
                continue;
            }
            let entries = &STRUCTURE_SET_ENTRIES
                [usize::from(ss.entry_start)..usize::from(ss.entry_start + ss.entry_len)];
            if !dimension_has_structure_set(self.dimension, entries) {
                continue;
            }

            #[cfg(test)]
            let time_str_built = std::time::Instant::now();
            if entries.len() == 1 {
                if let Some(start) = self.try_generate_structure(
                    StructureId(entries[0].structure_id),
                    chunk,
                    min_y,
                    max_y,
                    gen_height,
                    sea_level,
                    biome_fn,
                    height_fn,
                    column_is_solid.as_deref_mut(),
                ) {
                    out.push(start);
                }
            } else {
                let mut options: Vec<StaticStructureSetEntry> = entries.to_vec();
                let mut pick_rng = self.make_large_feature_random(chunk);
                let mut total: u32 = options.iter().map(|e| e.weight).sum();
                while !options.is_empty() && total > 0 {
                    let mut choice = pick_rng.next_int_bound(total as i32);
                    let mut idx = 0_usize;
                    while idx < options.len() {
                        choice -= options[idx].weight as i32;
                        if choice < 0 {
                            break;
                        }
                        idx += 1;
                    }
                    let selected = options[idx.min(options.len() - 1)];
                    if let Some(start) = self.try_generate_structure(
                        StructureId(selected.structure_id),
                        chunk,
                        min_y,
                        max_y,
                        gen_height,
                        sea_level,
                        biome_fn,
                        height_fn,
                        column_is_solid.as_deref_mut(),
                    ) {
                        out.push(start);
                        break;
                    }
                    options.remove(idx.min(options.len() - 1));
                    total = total.saturating_sub(selected.weight);
                }
            }
            #[cfg(test)]
            crate::vanilla_generator::record(80, time_str_built);
        }
        out
    }

    #[inline]
    fn make_large_feature_random(&self, chunk: ChunkPos) -> WorldgenRandom {
        let mut rng = WorldgenRandom::new_legacy(0);
        let leg = large_feature_seed(self.seed, chunk.x, chunk.z);
        rng.set_seed((leg.raw_seed() ^ 0x5DEECE66D_u64) as i64);
        rng
    }

    #[allow(clippy::too_many_arguments)]
    fn try_generate_structure<FCol>(
        &self,
        st_id: StructureId,
        chunk: ChunkPos,
        min_y: i32,
        max_y: i32,
        gen_height: i32,
        sea_level: i32,
        biome_fn: &mut impl FnMut(i32, i32, i32) -> BiomeId,
        height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
        column_is_solid: Option<&mut FCol>,
    ) -> Option<StructureStart>
    where
        FCol: FnMut(i32, i32, i32) -> bool,
    {
        let st = STRUCTURES.get(usize::from(st_id.0))?;
        let mut rng = self.make_large_feature_random(chunk);
        let center_x = (chunk.x << 4) + 8;
        let center_z = (chunk.z << 4) + 8;

        let check_col = |st: &StaticStructure,
                         bx: i32,
                         bz: i32,
                         biome_fn: &mut dyn FnMut(i32, i32, i32) -> BiomeId|
         -> bool {
            let min_qy = (min_y - 1).div_euclid(4);
            let max_qy = (max_y + 1).div_euclid(4);
            for qy in min_qy..=max_qy {
                let by = (qy << 2).clamp(min_y, max_y);
                let b = biome_fn(bx, by, bz);
                if structure_accepts_biome(st, b) {
                    return true;
                }
            }
            false
        };

        let is_valid_stub_biome = |st: &StaticStructure,
                                   pos: [i32; 3],
                                   biome_fn: &mut dyn FnMut(i32, i32, i32) -> BiomeId|
         -> bool {
            let qx = pos[0].div_euclid(4) << 2;
            let qy = pos[1].div_euclid(4).clamp(min_y >> 2, max_y >> 2) << 2;
            let qz = pos[2].div_euclid(4) << 2;
            let b = biome_fn(qx, qy.clamp(min_y, max_y), qz);
            structure_accepts_biome(st, b)
        };

        let pieces: Option<Vec<StructurePiece>> = match st.kind {
            StaticStructureKind::Jigsaw(cfg) => {
                let mut col_ok = |bx: i32, bz: i32| check_col(st, bx, bz, biome_fn);
                let center = prepare_jigsaw_center(
                    &cfg,
                    self.seed,
                    chunk,
                    &mut rng,
                    min_y,
                    gen_height,
                    sea_level,
                    &mut *height_fn,
                    Some(&mut col_ok),
                )?;
                if !is_valid_stub_biome(st, center.stub_pos, biome_fn) {
                    return None;
                }
                #[cfg(test)]
                let time_str_jig = std::time::Instant::now();
                let result = expand_jigsaw_children(
                    &cfg,
                    center,
                    &mut rng,
                    min_y,
                    gen_height,
                    &mut *height_fn,
                );
                #[cfg(test)]
                crate::vanilla_generator::record(81, time_str_jig);
                result
            }
            StaticStructureKind::BuriedTreasure => {
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                let surf = height_fn(center_x, center_z, HeightmapType::OceanFloorWg) - 1;
                if !is_valid_stub_biome(st, [center_x, surf, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_buried_treasure(chunk))
            }
            StaticStructureKind::Igloo => {
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                let center_surf = height_fn(center_x, center_z, HeightmapType::WorldSurfaceWg);
                if !is_valid_stub_biome(st, [center_x, center_surf - 1, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_igloo(chunk, &mut rng, center_surf))
            }
            StaticStructureKind::OceanRuin {
                temp,
                large_prob_bits,
                cluster_prob_bits,
            } => {
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                let ocean_surf = height_fn(center_x, center_z, HeightmapType::OceanFloorWg);
                if !is_valid_stub_biome(st, [center_x, ocean_surf - 1, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_ocean_ruin(
                    chunk,
                    &mut rng,
                    temp,
                    f32::from_bits(large_prob_bits),
                    f32::from_bits(cluster_prob_bits),
                    ocean_surf,
                ))
            }
            StaticStructureKind::Shipwreck { is_beached } => {
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                let hm = if is_beached {
                    HeightmapType::WorldSurfaceWg
                } else {
                    HeightmapType::OceanFloorWg
                };
                let surf = height_fn(center_x, center_z, hm);
                if !is_valid_stub_biome(st, [center_x, surf - 1, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_shipwreck(
                    chunk, &mut rng, is_beached, surf,
                ))
            }
            StaticStructureKind::DesertPyramid => {
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                if lowest_corner_height(chunk, 21, 21, height_fn) < sea_level {
                    return None;
                }
                let center_surf = height_fn(center_x, center_z, HeightmapType::WorldSurfaceWg);
                if !is_valid_stub_biome(st, [center_x, center_surf - 1, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_desert_pyramid(
                    chunk,
                    &mut rng,
                    center_surf,
                ))
            }
            StaticStructureKind::JungleTemple => {
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                if lowest_corner_height(chunk, 12, 15, height_fn) < sea_level {
                    return None;
                }
                let center_surf = height_fn(center_x, center_z, HeightmapType::WorldSurfaceWg);
                if !is_valid_stub_biome(st, [center_x, center_surf - 1, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_jungle_temple(chunk, &mut rng, center_surf))
            }
            StaticStructureKind::SwampHut => {
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                let center_surf = height_fn(center_x, center_z, HeightmapType::WorldSurfaceWg);
                if !is_valid_stub_biome(st, [center_x, center_surf - 1, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_swamp_hut(chunk, &mut rng, center_surf))
            }
            StaticStructureKind::OceanMonument => {
                if !ocean_monument_surrounding_ok(chunk, sea_level, min_y, max_y, biome_fn) {
                    return None;
                }
                if !check_col(st, center_x, center_z, biome_fn) {
                    return None;
                }
                let ocean_surf = height_fn(center_x, center_z, HeightmapType::OceanFloorWg);
                if !is_valid_stub_biome(st, [center_x, ocean_surf - 1, center_z], biome_fn) {
                    return None;
                }
                Some(dedicated::build_ocean_monument(chunk, &mut rng))
            }
            StaticStructureKind::Stronghold => {
                if !is_valid_stub_biome(st, [chunk.x << 4, 0, chunk.z << 4], biome_fn) {
                    return None;
                }
                Some(dedicated::build_stronghold(
                    chunk, &mut rng, sea_level, min_y,
                ))
            }
            StaticStructureKind::NetherFortress => {
                if !is_valid_stub_biome(st, [chunk.x << 4, 64, chunk.z << 4], biome_fn) {
                    return None;
                }
                Some(dedicated::build_nether_fortress(chunk, &mut rng))
            }
            StaticStructureKind::Mineshaft(mtype) => {
                let center_surf = height_fn(center_x, center_z, HeightmapType::WorldSurfaceWg);
                let built = dedicated::build_mineshaft(
                    chunk,
                    &mut rng,
                    mtype == MineshaftType::Mesa,
                    sea_level,
                    min_y,
                    center_surf,
                );
                let first_bb = built.first()?.bounding_box();
                if !is_valid_stub_biome(st, [center_x, first_bb.min_y, chunk.z << 4], biome_fn) {
                    return None;
                }
                Some(built)
            }
            StaticStructureKind::RuinedPortal {
                setup_start,
                setup_len,
            } => {
                let center_surf = height_fn(center_x, center_z, HeightmapType::WorldSurfaceWg);
                let center_biome = biome_fn(center_x, center_surf.clamp(min_y, max_y), center_z);
                let built = dedicated::build_ruined_portal(
                    chunk,
                    &mut rng,
                    setup_start,
                    setup_len,
                    center_biome,
                    [sea_level, min_y, center_surf],
                );
                let first = built.first()?;
                let stub_pos = match first {
                    StructurePiece::Template { pos, .. } => *pos,
                    _ => {
                        let bb = first.bounding_box();
                        [bb.min_x, bb.min_y, bb.min_z]
                    }
                };
                if !is_valid_stub_biome(st, stub_pos, biome_fn) {
                    return None;
                }
                Some(built)
            }
            StaticStructureKind::NetherFossil(hp) => {
                let col_dyn: Option<&mut dyn FnMut(i32, i32, i32) -> bool> =
                    column_is_solid.map(|f| f as &mut dyn FnMut(i32, i32, i32) -> bool);
                let built = dedicated::build_nether_fossil_with_column(
                    chunk, &mut rng, hp, min_y, gen_height, sea_level, col_dyn,
                );
                let first = built.first()?;
                let bb = first.bounding_box();
                let stub_pos = match first {
                    StructurePiece::Template { pos, .. } => *pos,
                    StructurePiece::Procedural {
                        kind:
                            dedicated::ProceduralPieceKind::NetherFossilPiece {
                                bx, bz, resolved_y, ..
                            },
                        ..
                    } => [*bx, resolved_y.unwrap_or(bb.min_y), *bz],
                    _ => [bb.min_x, bb.min_y, bb.min_z],
                };
                if !is_valid_stub_biome(st, stub_pos, biome_fn) {
                    return None;
                }
                Some(built)
            }
            StaticStructureKind::EndCity => {
                let bx = (chunk.x << 4) + 7;
                let bz = (chunk.z << 4) + 7;
                if !check_col(st, bx, bz, biome_fn) {
                    return None;
                }
                let surf = height_fn(bx, bz, HeightmapType::WorldSurfaceWg) - 1;
                let built = dedicated::build_end_city(chunk, &mut rng, surf)?;
                let first_bb = built.first()?.bounding_box();
                if !is_valid_stub_biome(st, [bx, first_bb.min_y, bz], biome_fn) {
                    return None;
                }
                Some(built)
            }
            StaticStructureKind::WoodlandMansion => {
                let bx = (chunk.x << 4) + 7;
                let bz = (chunk.z << 4) + 7;
                if !check_col(st, bx, bz, biome_fn) {
                    return None;
                }
                let surf = height_fn(bx, bz, HeightmapType::WorldSurfaceWg) - 1;
                let built = dedicated::build_woodland_mansion(chunk, &mut rng, surf)?;
                let first_bb = built.first()?.bounding_box();
                if !is_valid_stub_biome(st, [bx, first_bb.min_y, bz], biome_fn) {
                    return None;
                }
                Some(built)
            }
        };

        let pieces = pieces?;
        if pieces.is_empty() {
            return None;
        }
        let mut agg_bb = pieces[0].bounding_box();
        for p in &pieces[1..] {
            agg_bb = agg_bb.encapsulating(p.bounding_box());
        }
        if st.terrain_adaptation != TerrainAdaptation::None {
            agg_bb = agg_bb.inflated_by(12);
        }
        Some(StructureStart {
            structure_id: st_id,
            chunk_pos: chunk,
            terrain_adaptation: st.terrain_adaptation,
            step: st.step,
            bounding_box: agg_bb,
            pieces,
        })
    }
}

fn dimension_has_structure_set(dim: DimensionId, entries: &[StaticStructureSetEntry]) -> bool {
    let (lo_range, hi_range) = match dim {
        DimensionId::Overworld => (0..56_u16, 0..0_u16),
        DimensionId::Nether => (56..61_u16, 0..0_u16),
        DimensionId::End => (61..64_u16, 64..66_u16),
    };
    let mut dim_lo = 0_u64;
    let mut dim_hi = 0_u64;
    for b in lo_range {
        dim_lo |= 1_u64 << b;
    }
    for b in hi_range {
        dim_hi |= 1_u64 << (b - 64);
    }
    entries.iter().any(|e| {
        let st = &STRUCTURES[usize::from(e.structure_id)];
        (st.biome_mask_lo & dim_lo) != 0 || (st.biome_mask_hi & dim_hi) != 0
    })
}

fn lowest_corner_height(
    chunk: ChunkPos,
    size_x: i32,
    size_z: i32,
    height_fn: &mut impl FnMut(i32, i32, HeightmapType) -> i32,
) -> i32 {
    let min_x = chunk.x << 4;
    let min_z = chunk.z << 4;
    let h00 = height_fn(min_x, min_z, HeightmapType::WorldSurfaceWg) - 1;
    let h01 = height_fn(min_x, min_z + size_z, HeightmapType::WorldSurfaceWg) - 1;
    let h10 = height_fn(min_x + size_x, min_z, HeightmapType::WorldSurfaceWg) - 1;
    let h11 = height_fn(
        min_x + size_x,
        min_z + size_z,
        HeightmapType::WorldSurfaceWg,
    ) - 1;
    h00.min(h01).min(h10).min(h11)
}

fn is_required_ocean_monument_surrounding(biome: BiomeId) -> bool {
    // `#minecraft:is_ocean` (42..=50) and `#minecraft:is_river` (37..=38)
    matches!(biome.0, 37 | 38 | 42..=50)
}

fn ocean_monument_surrounding_ok(
    chunk: ChunkPos,
    sea_level: i32,
    min_y: i32,
    max_y: i32,
    biome_fn: &mut impl FnMut(i32, i32, i32) -> BiomeId,
) -> bool {
    let ox = (chunk.x << 4) + 9;
    let oz = (chunk.z << 4) + 9;
    let x0 = (ox - 29).div_euclid(4);
    let x1 = (ox + 29).div_euclid(4);
    let y0 = (sea_level - 29).div_euclid(4);
    let y1 = (sea_level + 29).div_euclid(4);
    let z0 = (oz - 29).div_euclid(4);
    let z1 = (oz + 29).div_euclid(4);
    for qz in z0..=z1 {
        for qx in x0..=x1 {
            for qy in y0..=y1 {
                let b = biome_fn(qx << 2, (qy << 2).clamp(min_y, max_y), qz << 2);
                if !is_required_ocean_monument_surrounding(b) {
                    return false;
                }
            }
        }
    }
    true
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
    fn structure_columns_preserve_scalar_support_and_accumulation() {
        let bounds = BoundingBox::new(-9, 52, -4, 8, 77, 13);
        let pieces = [
            TerrainAdaptation::Bury,
            TerrainAdaptation::BeardBox,
            TerrainAdaptation::Encapsulate,
            TerrainAdaptation::BeardThin,
        ]
        .into_iter()
        .zip([-5, 3, -1, 4])
        .map(|(adaptation, ground_level_delta)| BeardRigid {
            box_bb: bounds,
            adaptation,
            ground_level_delta,
        })
        .collect();
        let beard = Beardifier {
            pieces,
            junctions: vec![JigsawJunction {
                source_x: 7,
                source_ground_y: 62,
                source_z: -1,
                delta_y: 3,
                dest_projection: Projection::Rigid,
            }],
            affected_box: Some(bounds.inflated_by(24)),
        };
        let mut column = [0.0; 144];
        for x in -35..=34 {
            for z in -30..=39 {
                beard.beardifier_column(x, -8, z, &mut column);
                for (i, value) in column.iter().enumerate() {
                    let expected = beard.sample(x, i as i32 - 8, z);
                    assert_eq!(value.to_bits(), expected.to_bits());
                }
            }
        }
    }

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
        let sh_bb = sh_pieces
            .iter()
            .fold(sh_pieces[0].bounding_box(), |acc, p| {
                acc.encapsulating(p.bounding_box())
            });
        let sh_start = StructureStart {
            structure_id: structure_from_name("minecraft:stronghold")
                .ok_or_else(|| "missing stronghold".to_owned())?,
            chunk_pos: ChunkPos { x: 10, z: 10 },
            terrain_adaptation: TerrainAdaptation::Bury,
            step: GenerationStep::SurfaceStructures,
            bounding_box: sh_bb,
            pieces: sh_pieces,
        };
        let mut sink = TestStructureSink::default();
        place_structure_start(&sh_start, 42, sh_bb, &mut sink);
        assert!(
            sink.spawners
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
        assert!(fort.len() >= 4);
        let ec = dedicated::build_end_city(ChunkPos { x: 20, z: 20 }, &mut d_rng, 64);
        assert!(ec.is_some());
        let ms = dedicated::build_mineshaft(ChunkPos { x: 0, z: 0 }, &mut d_rng, true, 63, -64, 70);
        assert!(ms.len() >= 5);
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
        assert!(planner.empty_starts.len() <= 4096);
        for pos in planner.empty_starts.iter().flatten() {
            assert!(planner.starts_cache.get(pos).is_some_and(Vec::is_empty));
        }
        Ok(())
    }

    type TestBeRecord = ([i32; 3], Vec<(&'static str, StaticNbtValue)>, bool);

    #[derive(Default)]
    struct TestStructureSink {
        blocks: HashMap<[i32; 3], VanillaBlockState>,
        heights: HashMap<(i32, i32), i32>,
        loot_chests: Vec<PlacedLootChestMeta>,
        spawners: Vec<PlacedSpawnerMeta>,
        block_entities: Vec<PlacedBlockEntityMeta>,
        entities: Vec<PlacedEntityMeta>,
        be_data: Vec<TestBeRecord>,
    }

    impl StructureBlockSink for TestStructureSink {
        fn get_block(&self, x: i32, y: i32, z: i32) -> VanillaBlockState {
            self.blocks
                .get(&[x, y, z])
                .copied()
                .unwrap_or(VanillaBlockState::AIR)
        }

        fn set_block(&mut self, x: i32, y: i32, z: i32, state: VanillaBlockState) {
            self.blocks.insert([x, y, z], state);
        }

        fn add_loot_chest(&mut self, meta: PlacedLootChestMeta) {
            self.loot_chests.push(meta);
        }

        fn add_spawner(&mut self, meta: PlacedSpawnerMeta) {
            self.spawners.push(meta);
        }

        fn add_block_entity_meta(&mut self, meta: PlacedBlockEntityMeta) {
            self.block_entities.push(meta);
        }

        fn add_entity(&mut self, meta: PlacedEntityMeta) {
            self.entities.push(meta);
        }

        fn get_height(&self, _kind: HeightmapType, x: i32, z: i32) -> Option<i32> {
            self.heights.get(&(x, z)).copied()
        }

        fn set_block_entity_data(
            &mut self,
            pos: [i32; 3],
            data: &[(&'static str, StaticNbtValue)],
            cleared: bool,
        ) {
            self.be_data.push((pos, data.to_vec(), cleared));
        }
    }

    #[test]
    fn alias_index_preserves_precedence_across_structure_starts() {
        let empty = PoolAliasLookup::default();
        let mut aliases = PoolAliasLookup::default();
        for (slot, pool) in TEMPLATE_POOLS.iter().enumerate() {
            let id = TemplatePoolId(slot as u8);
            assert_eq!(empty.lookup(Some(id), 0), id);
            let Some(idx) = STRING_TABLE.iter().position(|&s| s == pool.name) else {
                continue;
            };
            aliases.map.clear();
            aliases.map.insert(idx as u16, TemplatePoolId(1));
            assert_eq!(aliases.lookup(Some(id), u16::MAX), TemplatePoolId(1));
            aliases.map.insert(u16::MAX, TemplatePoolId(2));
            assert_eq!(aliases.lookup(Some(id), u16::MAX), TemplatePoolId(2));
            assert_eq!(aliases.lookup(None, u16::MAX), TemplatePoolId(2));
            assert_eq!(empty.lookup(Some(id), u16::MAX), id);
        }
        assert_eq!(empty.lookup(None, 0), TemplatePoolId(124));
    }

    #[test]
    fn cached_jigsaws_keep_translation_priority_and_random_draws() {
        for i in 0..TEMPLATE_POOL_COUNT {
            let pool = TemplatePoolId(i as u8);
            assert_eq!(pool_max_size(pool), measure_pool(pool));
        }
        let mut expected = WorldgenRandom::new_legacy(2408);
        let mut actual = WorldgenRandom::new_legacy(2408);
        for i in 0..TEMPLATE_COUNT {
            let id = TemplateId(i as u16);
            let Some(slice) = template_shard_data(id) else {
                continue;
            };
            for rot in Rotation::ALL {
                for pos in [[0, 0, 0], [-812, 57, 39]] {
                    let mut reference = relative_jigsaws(&slice, rot);
                    for j in &mut reference {
                        j.pos = std::array::from_fn(|axis| j.pos[axis] + pos[axis]);
                    }
                    shuffle_jigsaws(&mut reference, &mut expected);
                    let found = template_jigsaws(id, pos, rot, &mut actual);
                    assert_eq!(found, reference);
                    assert_eq!(actual.next_long(), expected.next_long());
                }
            }
        }
    }

    #[test]
    fn jigsaw_reservations_match_deflated_voxel_subtractions() {
        let bounds = BoundingBox::new(-12, -7, -9, 11, 10, 13);
        let center = BoundingBox::new(-14, -2, -3, 3, 5, 4);
        let mut rng = WorldgenRandom::new_legacy(12037);
        for inside in [false, true] {
            let mut space = JigsawSpace::new(if inside { center } else { bounds });
            let mut free = VoxelShape::from_bounding_box(space.bounds);
            if !inside {
                space.occupied.push(center);
                free = VoxelShape::join_unoptimized(
                    &free,
                    &VoxelShape::from_bounding_box(center),
                    ShapeBooleanOp::OnlyFirst,
                );
            }
            let mut check = |piece| {
                let blocked = VoxelShape::join_is_not_empty(
                    &free,
                    &VoxelShape::from_deflated_bounding_box(piece, 0.25),
                    ShapeBooleanOp::OnlySecond,
                );
                assert_eq!(space.reserve(piece), !blocked, "{piece:?} inside={inside}");
                if !blocked {
                    free = VoxelShape::join_unoptimized(
                        &free,
                        &VoxelShape::from_bounding_box(piece),
                        ShapeBooleanOp::OnlyFirst,
                    );
                }
            };
            for x in [-14, -12, 3, 4, 4, 5, 11, 12] {
                check(BoundingBox::new(x, 0, 0, x, 0, 0));
            }
            for _ in 0..512 {
                let x = rng.next_int_bound(30) - 16;
                let y = rng.next_int_bound(19) - 9;
                let z = rng.next_int_bound(26) - 11;
                check(BoundingBox::new(
                    x,
                    y,
                    z,
                    x + rng.next_int_bound(6),
                    y + rng.next_int_bound(5),
                    z + rng.next_int_bound(6),
                ));
            }
        }
    }

    #[test]
    fn voxel_shape_attach_inside_source_and_boolean_ops_work() {
        let outer = VoxelShape::from_aabb(0.0, 0.0, 0.0, 20.0, 20.0, 20.0);
        let center_bb = BoundingBox::new(4, 4, 4, 15, 15, 15);
        let context_free = VoxelShape::join_unoptimized(
            &outer,
            &VoxelShape::from_bounding_box(center_bb),
            ShapeBooleanOp::OnlyFirst,
        );
        // Inside center_bb is NOT in context_free, so OnlySecond detects collision
        let inside_child = BoundingBox::new(6, 6, 6, 8, 8, 8);
        assert!(VoxelShape::join_is_not_empty(
            &context_free,
            &VoxelShape::from_deflated_bounding_box(inside_child, 0.25),
            ShapeBooleanOp::OnlySecond
        ));

        // Separate sourceFree carved inside center_bb permits non-overlapping inside children,
        // and blocks overlapping inside children even with 0.25 deflation.
        let mut source_free = VoxelShape::from_bounding_box(center_bb);
        assert!(!VoxelShape::join_is_not_empty(
            &source_free,
            &VoxelShape::from_deflated_bounding_box(inside_child, 0.25),
            ShapeBooleanOp::OnlySecond
        ));
        source_free = VoxelShape::join_unoptimized(
            &source_free,
            &VoxelShape::from_bounding_box(inside_child),
            ShapeBooleanOp::OnlyFirst,
        );
        // Touching face (x=9) is allowed; overlapping (x=8) is blocked
        let touching = BoundingBox::new(9, 6, 6, 11, 8, 8);
        assert!(!VoxelShape::join_is_not_empty(
            &source_free,
            &VoxelShape::from_deflated_bounding_box(touching, 0.25),
            ShapeBooleanOp::OnlySecond
        ));
        let overlapping = BoundingBox::new(8, 6, 6, 10, 8, 8);
        assert!(VoxelShape::join_is_not_empty(
            &source_free,
            &VoxelShape::from_deflated_bounding_box(overlapping, 0.25),
            ShapeBooleanOp::OnlySecond
        ));
    }

    #[test]
    fn list_pool_element_places_all_sub_elements_and_feature_element_has_bb() -> Result<(), String>
    {
        let list_elem = StaticPoolElement {
            weight: 1,
            projection: Projection::Rigid,
            kind: StaticPoolElementKind::List { start: 4, len: 2 },
        };
        let list_bb = element_bounding_box(list_elem, [0, 64, 0], Rotation::None)
            .ok_or_else(|| "missing list bounding box".to_owned())?;
        let piece = build_pool_element_piece(
            list_elem,
            [0, 64, 0],
            Rotation::None,
            list_bb,
            1,
            Projection::Rigid,
            LiquidSettings::ApplyWaterlogging,
        )
        .ok_or_else(|| "failed to build list piece".to_owned())?;
        let StructurePiece::List { ref sub_pieces, .. } = piece else {
            return Err("expected StructurePiece::List".to_owned());
        };
        assert_eq!(sub_pieces.len(), 2);

        // Place only sub_piece[1] vs full List piece: List piece must place blocks from BOTH
        let mut sink_first_only = TestStructureSink::default();
        let mut sink_full_list = TestStructureSink::default();
        let clip = BoundingBox::new(-16, 0, -16, 48, 128, 48);
        let st_id = structure_from_name("minecraft:village_plains")
            .ok_or_else(|| "missing village_plains".to_owned())?;
        let first_only_start = StructureStart {
            structure_id: st_id,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: TerrainAdaptation::BeardThin,
            step: GenerationStep::SurfaceStructures,
            bounding_box: list_bb,
            pieces: vec![sub_pieces[0].clone()],
        };
        let full_list_start = StructureStart {
            structure_id: st_id,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: TerrainAdaptation::BeardThin,
            step: GenerationStep::SurfaceStructures,
            bounding_box: list_bb,
            pieces: vec![piece],
        };
        place_structure_start(&first_only_start, 100, clip, &mut sink_first_only);
        place_structure_start(&full_list_start, 100, clip, &mut sink_full_list);
        assert!(
            sink_full_list.blocks.len() > sink_first_only.blocks.len(),
            "ListPoolElement must place all sub-elements, not just subs[0]"
        );

        // FeaturePoolElement bounding box & down_south jigsaw
        let feat_elem = StaticPoolElement {
            weight: 1,
            projection: Projection::Rigid,
            kind: StaticPoolElementKind::Feature(crate::vanilla_features::PlacedFeatureId::PileHay),
        };
        let fbb = element_bounding_box(feat_elem, [5, 70, 9], Rotation::Clockwise90)
            .ok_or_else(|| "missing feature bb".to_owned())?;
        assert_eq!(fbb, BoundingBox::new(5, 70, 9, 5, 70, 9));
        let mut rng = WorldgenRandom::new_xoroshiro(1);
        let fj = element_jigsaws(feat_elem, [5, 70, 9], Rotation::Clockwise180, &mut rng);
        assert_eq!(fj.len(), 1);
        assert_eq!(fj[0].front_and_top(), ("down", "south"));
        assert!(!fj[0].aligned_joint);
        Ok(())
    }

    #[test]
    fn gravity_processor_shifts_terrain_matching_pieces_per_column() -> Result<(), String> {
        let tid = template_from_name("minecraft:village/plains/streets/straight_01")
            .ok_or_else(|| "missing village street template".to_owned())?;
        let slice = template_shard_data(tid).ok_or_else(|| "missing shard".to_owned())?;
        let sx = i32::from(slice.entry.size[0]);
        let sz = i32::from(slice.entry.size[2]);
        let bb = template_bounding_box(tid, [0, 64, 0], Rotation::None, Mirror::None, [0, 0, 0]);
        let st_id = structure_from_name("minecraft:village_plains")
            .ok_or_else(|| "missing village_plains".to_owned())?;
        let start = StructureStart {
            structure_id: st_id,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: TerrainAdaptation::BeardThin,
            step: GenerationStep::SurfaceStructures,
            bounding_box: BoundingBox::new(bb.min_x, -64, bb.min_z, bb.max_x, 319, bb.max_z),
            pieces: vec![StructurePiece::Template {
                template_id: tid,
                pos: [0, 64, 0],
                rotation: Rotation::None,
                mirror: Mirror::None,
                pivot: [0, 0, 0],
                processor_list: ProcessorListId(6),
                legacy: false,
                liquid_settings: LiquidSettings::ApplyWaterlogging,
                palette_index: 0,
                ground_level_delta: 1,
                projection: Projection::TerrainMatching,
                bounding_box: bb,
                junctions: Vec::new(),
                ruined_portal_props: None,
            }],
        };

        let mut sink = TestStructureSink::default();
        for x in 0..sx {
            for z in 0..sz {
                // Sloped terrain: x=0 has surface 70 (first air 71), x>0 has surface 64 (first air 65)
                sink.heights.insert((x, z), if x == 0 { 71 } else { 65 });
            }
        }
        let clip = BoundingBox::new(-16, -64, -16, 32, 319, 32);
        place_structure_start(&start, 42, clip, &mut sink);
        assert!(
            sink.blocks.keys().any(|p| p[0] == 0 && p[1] == 70),
            "column x=0 should drop to surface_y - 1 = 70"
        );
        assert!(
            sink.blocks.keys().any(|p| p[0] > 0 && p[1] == 64),
            "column x>0 should drop to surface_y - 1 = 64"
        );

        let mut region = StagedChunkRegion::new_filled(
            42,
            ChunkPos { x: 0, z: 0 },
            -64,
            384,
            63,
            VanillaBlockState::AIR,
            BIOME_PLAINS,
        )
        .map_err(|e| format!("{e:?}"))?;
        let reg_sink = RegionStructureSink::new(&mut region);
        assert_eq!(
            reg_sink.get_height(HeightmapType::WorldSurfaceWg, 0, 0),
            Some(-64)
        );
        Ok(())
    }

    #[test]
    fn block_age_blackstone_lava_ignore_linear_pos_and_be_modifiers_work() -> Result<(), String> {
        let stone_bricks = blocks::default_state_by_name("stone_bricks")
            .ok_or_else(|| "missing stone_bricks".to_owned())?;
        let cobble_stairs = blocks::default_state_by_name("cobblestone_stairs")
            .and_then(|s| blocks::with_property(s, "facing", "east"))
            .ok_or_else(|| "missing cobblestone_stairs".to_owned())?;
        let lava =
            blocks::default_state_by_name("lava").ok_or_else(|| "missing lava".to_owned())?;
        let oak_fence = blocks::default_state_by_name("oak_fence")
            .ok_or_else(|| "missing oak_fence".to_owned())?;
        let structure_block = blocks::default_state_by_name("structure_block")
            .ok_or_else(|| "missing structure_block".to_owned())?;
        let obsidian = blocks::default_state_by_name("obsidian")
            .ok_or_else(|| "missing obsidian".to_owned())?;
        let chest =
            blocks::default_state_by_name("chest").ok_or_else(|| "missing chest".to_owned())?;
        let stone_bricks_id =
            blocks::block_from_name("stone_bricks").ok_or_else(|| "missing id".to_owned())?;
        let obsidian_id =
            blocks::block_from_name("obsidian").ok_or_else(|| "missing id".to_owned())?;

        // 1. BlockIgnore + BlackstoneReplace + LavaSubmerged
        let mut cells = vec![
            ProcessedBlockInfo::new([0, 64, 0], 0, structure_block),
            ProcessedBlockInfo::new([1, 64, 0], 0, VanillaBlockState::AIR),
            ProcessedBlockInfo::new([2, 64, 0], 0, cobble_stairs),
            ProcessedBlockInfo::new([3, 64, 0], 0, oak_fence),
        ];
        apply_structure_processors(
            &[
                StructureProcessorKind::BlockIgnore(BlockIgnoreMode::StructureAndAir),
                StructureProcessorKind::BlackstoneReplace,
                StructureProcessorKind::LavaSubmergedBlock,
            ],
            123,
            [0, 64, 0],
            &mut cells,
            |x, _, _| {
                if x == 3 { lava } else { VanillaBlockState::AIR }
            },
            |_, _, _| None,
        );
        assert_eq!(cells.len(), 2);
        let b2_name = blocks::state_to_block(cells[0].state)
            .and_then(blocks::block_meta)
            .map(|m| m.name);
        assert_eq!(b2_name, Some("blackstone_stairs"));
        assert_eq!(blocks::get_property(cells[0].state, "facing"), Some("east"));
        assert_eq!(
            blocks::state_to_block(cells[1].state),
            blocks::block_from_name("lava")
        );

        // 2. BlockAgeProcessor (mossiness = 1.0 replaces eligible stone_bricks/slabs/walls)
        let mut age_cells: Vec<ProcessedBlockInfo> = (0..16)
            .map(|x| ProcessedBlockInfo::new([x, 64, 0], 0, stone_bricks))
            .collect();
        apply_block_age_processor(1.0, &mut age_cells);
        assert!(
            age_cells.iter().any(|c| c.state != stone_bricks),
            "BlockAgeProcessor should replace stone bricks deterministically"
        );

        // 3. LinearPosTest + Clear / AppendStatic block-entity modifiers
        let mut rule_cells = vec![
            ProcessedBlockInfo::new([0, 64, 0], 0, stone_bricks),
            ProcessedBlockInfo::new([20, 64, 0], 0, obsidian),
        ];
        apply_structure_processors(
            &[StructureProcessorKind::Rule(vec![
                StructureRule {
                    input: StaticRulePred::BlockMatch(stone_bricks_id.0),
                    location: StaticLocPred::AlwaysTrue,
                    position: RulePosPredicate::Linear {
                        min_chance: 1.0,
                        max_chance: 0.0,
                        min_dist: 0,
                        max_dist: 10,
                    },
                    output_state: chest,
                    block_entity_modifier: RuleBlockEntityModifier::Clear,
                },
                StructureRule {
                    input: StaticRulePred::BlockMatch(obsidian_id.0),
                    location: StaticLocPred::AlwaysTrue,
                    position: RulePosPredicate::Linear {
                        min_chance: 0.0,
                        max_chance: 1.0,
                        min_dist: 5,
                        max_dist: 15,
                    },
                    output_state: chest,
                    block_entity_modifier: RuleBlockEntityModifier::AppendStatic(vec![(
                        "CustomName",
                        StaticNbtValue::String("ironleaf_vault"),
                    )]),
                },
            ])],
            1,
            [0, 64, 0],
            &mut rule_cells,
            |_, _, _| VanillaBlockState::AIR,
            |_, _, _| None,
        );
        assert_eq!(rule_cells[0].state, chest);
        assert!(rule_cells[0].cleared_block_entity);
        assert_eq!(rule_cells[1].state, chest);
        assert!(!rule_cells[1].cleared_block_entity);
        assert_eq!(
            rule_cells[1].block_entity_data.as_deref(),
            Some(&[("CustomName", StaticNbtValue::String("ironleaf_vault"))][..])
        );
        Ok(())
    }

    #[test]
    fn place_structure_start_with_rng_and_step_metadata_work() -> Result<(), String> {
        let st_id = structure_from_name("minecraft:village_plains")
            .ok_or_else(|| "missing village_plains".to_owned())?;
        let (step_idx, struct_idx) =
            structure_step_and_index(st_id).ok_or_else(|| "missing step/index".to_owned())?;
        assert_eq!(step_idx, GenerationStep::SurfaceStructures as usize);
        let list = structures_for_step(GenerationStep::SurfaceStructures);
        assert_eq!(list.get(struct_idx).copied(), Some(st_id));

        let mut rng_a = WorldgenRandom::new_xoroshiro(777);
        let deco_seed = rng_a.set_decoration_seed(777, 0, 0);
        rng_a.set_feature_seed(deco_seed, struct_idx, step_idx);
        let mut rng_b = rng_a;

        let mut sh_rng = WorldgenRandom::new_xoroshiro(42);
        let sh_pieces = dedicated::build_stronghold(ChunkPos { x: 0, z: 0 }, &mut sh_rng, 63, -64);
        let start = StructureStart {
            structure_id: structure_from_name("minecraft:stronghold")
                .ok_or_else(|| "missing stronghold".to_owned())?,
            chunk_pos: ChunkPos { x: 0, z: 0 },
            terrain_adaptation: TerrainAdaptation::Bury,
            step: GenerationStep::SurfaceStructures,
            bounding_box: BoundingBox::new(-100, -50, -100, 100, 50, 100),
            pieces: sh_pieces,
        };
        let clip = BoundingBox::new(-16, -64, -16, 48, 128, 48);
        let mut sink_a = TestStructureSink::default();
        let mut sink_b = TestStructureSink::default();
        place_structure_start_with_rng(&start, 777, clip, &mut sink_a, &mut rng_a);
        start.place_structure_start_with_rng(777, clip, &mut sink_b, &mut rng_b);
        assert_eq!(sink_a.blocks, sink_b.blocks);
        assert_eq!(sink_a.loot_chests, sink_b.loot_chests);
        assert_eq!(sink_a.spawners, sink_b.spawners);

        // Per-structure findGenerationPoint checks 3D underground biomes (DeepDark at y=-27 under Plains surface)
        let ancient_city_set = structure_set_from_name("minecraft:ancient_cities")
            .ok_or_else(|| "missing ancient_cities".to_owned())?
            .0 as usize;
        let planner = StructurePlanner::new(DimensionId::Overworld, 12345, None);
        let mut target_chunk = None;
        for cx in -32..=32 {
            for cz in -32..=32 {
                let c = ChunkPos { x: cx, z: cz };
                if planner.is_placement_chunk_for_set(ancient_city_set, c) {
                    target_chunk = Some(c);
                    break;
                }
            }
            if target_chunk.is_some() {
                break;
            }
        }
        let c = target_chunk.ok_or_else(|| "no ancient_city placement chunk found".to_owned())?;
        let mut p_mut = planner;
        let mut biome_3d = |_x: i32, y: i32, _z: i32| {
            if y < 0 {
                crate::vanilla_biomes::BIOME_DEEP_DARK
            } else {
                BIOME_PLAINS
            }
        };
        let mut flat_h = |_x: i32, _z: i32, _hm: HeightmapType| 64;
        let starts = p_mut.starts_at_source_chunk(c, &mut biome_3d, &mut flat_h);
        assert!(
            starts.iter().any(|s| s.structure_id
                == structure_from_name("minecraft:ancient_city").unwrap_or(StructureId(0))),
            "AncientCity must generate when DeepDark is at y=-27 even if surface is Plains"
        );
        Ok(())
    }
}
