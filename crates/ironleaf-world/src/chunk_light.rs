//! Nibble-packed 16x16x16 BFS sky + block lighting engine matching Minecraft 26.3
//! `DataLayer` (YZX nibble layout, low nibble even, high nibble odd) across 18-layer
//! (16-section Nether/End) or 26-layer (24-section Overworld) chunk columns, with:
//! - Directional `VoxelShape` 6-face occlusion (`Shapes.faceShapeOccludes` 8x8 masks),
//! - `ChunkSkyLightSources` lowest-source column tracking and downward sky propagation,
//! - Out-of-world `Layer 0` (`min_y - 16..min_y`) and `Top Layer` (`max_y..max_y + 16`)
//!   3D BFS horizontal diffusion, and
//! - Stateful incremental cross-chunk `ChunkLightEngine` (`check_node` ->
//!   `propagate_decreases` -> `propagate_increases` -> `affected_sections`).

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

use ironleaf_model::{
    BlockPos, BlockState, BlockWorld, ChunkPos, DimensionGeometry, MAX_VANILLA_BLOCK_STATE,
    VanillaBlockState, blocks,
};

use crate::{CHUNK_MIN_Y, CHUNK_SECTION_COUNT, ChunkSectionView, ChunkStore, SECTION_CELLS};

mod prepared;
pub(crate) use prepared::PreparedLight;

pub const LIGHT_LAYER_COUNT: usize = CHUNK_SECTION_COUNT + 2;
pub const LIGHT_LAYER_BYTES: usize = 2048;
pub const LIGHT_CELLS_PER_LAYER: usize = 4096;
pub const CHUNK_HEIGHT_CELLS: usize = CHUNK_SECTION_COUNT * 16;
pub const CHUNK_TOTAL_CELLS: usize = 16 * CHUNK_HEIGHT_CELLS * 16;
pub const MAX_LIGHT_LEVEL: u8 = 15;
pub const ALL_LIGHT_LAYERS_MASK: u32 = (1_u32 << LIGHT_LAYER_COUNT) - 1;

const PAD_WIDTH: usize = 48;
const PAD_COL_STRIDE: usize = PAD_WIDTH;
const PAD_LAYER_CELLS: usize = PAD_WIDTH * PAD_WIDTH;

/// Bit in `ironleaf_model::blocks::state_flags` indicating `canOcclude`.
const FLAG_CAN_OCCLUDE: u16 = 0x0800;

const SECTION_HAS_DATA_BIT: u8 = 32;
const SECTION_NEIGHBOR_MASK: u8 = 31;
const ALL_DIRECTIONS_MASK: u8 = 0b0011_1111;

/// Six cardinal propagation directions ordered identically to MC 26.3 `Direction.values()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LightDirection {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl LightDirection {
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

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
    pub const fn delta(self) -> (i32, i32, i32) {
        match self {
            Self::Down => (0, -1, 0),
            Self::Up => (0, 1, 0),
            Self::North => (0, 0, -1),
            Self::South => (0, 0, 1),
            Self::West => (-1, 0, 0),
            Self::East => (1, 0, 0),
        }
    }

    #[inline]
    pub const fn bit(self) -> u8 {
        1_u8 << (self as u8)
    }

    #[inline]
    pub const fn skip_mask(self) -> u8 {
        ALL_DIRECTIONS_MASK & !self.bit()
    }
}

/// Per-block optical properties for lighting propagation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockLightProps {
    /// Light attenuation in `[0, 15]`. Values `>= 15` are fully opaque and block all light;
    /// `0` lets skylight fall straight down unattenuated and attenuates BFS steps by `1`;
    /// `1..=14` attenuates light by `opacity` per step.
    pub opacity: u8,
    /// Block light emission in `[0, 15]` (0 = non-emissive).
    pub emission: u8,
}

impl BlockLightProps {
    pub const TRANSPARENT: Self = Self {
        opacity: 0,
        emission: 0,
    };
    pub const OPAQUE: Self = Self {
        opacity: 15,
        emission: 0,
    };

    #[inline]
    pub const fn new(opacity: u8, emission: u8) -> Self {
        Self { opacity, emission }
    }

    #[inline]
    pub const fn is_air(self) -> bool {
        self.opacity == 0 && self.emission == 0
    }

    #[inline]
    pub const fn blocks_sky(self) -> bool {
        self.opacity > 0
    }

    /// Extends scalar `BlockLightProps` with directional 8x8 face occlusion masks.
    #[inline]
    pub const fn with_face_shapes(
        self,
        use_shape_occlusion: bool,
        face_occlusion_masks: [u64; 6],
    ) -> BlockLightShapeProps {
        BlockLightShapeProps {
            opacity: self.opacity,
            emission: self.emission,
            use_shape_occlusion,
            face_occlusion_masks,
        }
    }

    /// Builds full shape-aware optical properties for a canonical MC 26.3 `BlockState`.
    #[inline]
    pub fn from_vanilla_state(state: BlockState) -> BlockLightShapeProps {
        vanilla_light_shape_props(state)
    }
}

/// Extended per-block lighting properties including MC 26.3 `useShapeForLightOcclusion`
/// and 6-direction `8x8` face coverage bitmasks (`[Down, Up, North, South, West, East]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockLightShapeProps {
    pub opacity: u8,
    pub emission: u8,
    pub use_shape_occlusion: bool,
    pub face_occlusion_masks: [u64; 6],
}

impl BlockLightShapeProps {
    pub const TRANSPARENT: Self = Self {
        opacity: 0,
        emission: 0,
        use_shape_occlusion: false,
        face_occlusion_masks: [0; 6],
    };
    pub const OPAQUE: Self = Self {
        opacity: 15,
        emission: 0,
        use_shape_occlusion: false,
        face_occlusion_masks: [0; 6],
    };

    #[inline]
    pub const fn new(opacity: u8, emission: u8) -> Self {
        Self {
            opacity,
            emission,
            use_shape_occlusion: false,
            face_occlusion_masks: [0; 6],
        }
    }

    #[inline]
    pub const fn with_face_shapes(
        mut self,
        use_shape_occlusion: bool,
        face_occlusion_masks: [u64; 6],
    ) -> Self {
        self.use_shape_occlusion = use_shape_occlusion;
        self.face_occlusion_masks = face_occlusion_masks;
        self
    }

    #[inline]
    pub fn from_vanilla_state(state: BlockState) -> Self {
        vanilla_light_shape_props(state)
    }

    #[inline]
    pub const fn is_empty_shape(self) -> bool {
        !self.use_shape_occlusion
    }

    /// Matches MC 26.3 `LightEngine.shapeOccludes(fromState, toState, direction)`.
    #[inline]
    pub const fn shape_occludes(self, to: Self, dir: LightDirection) -> bool {
        if !self.use_shape_occlusion && !to.use_shape_occlusion {
            return false;
        }
        let from_face = if self.use_shape_occlusion {
            self.face_occlusion_masks[dir as usize]
        } else {
            0
        };
        let to_face = if to.use_shape_occlusion {
            to.face_occlusion_masks[dir.opposite() as usize]
        } else {
            0
        };
        face_shape_occludes(from_face, to_face)
    }
}

impl From<BlockLightProps> for BlockLightShapeProps {
    #[inline]
    fn from(v: BlockLightProps) -> Self {
        Self {
            opacity: v.opacity,
            emission: v.emission,
            use_shape_occlusion: false,
            face_occlusion_masks: [0; 6],
        }
    }
}

/// Returns `true` when the union of two `8x8` face masks covers the entire `1x1` block face,
/// matching `Shapes.faceShapeOccludes(fromShape, toShape)`.
#[inline]
pub const fn face_shape_occludes(from_mask: u64, to_mask: u64) -> bool {
    (from_mask | to_mask) == u64::MAX
}

static VANILLA_SHAPE_PROPS_CACHE: OnceLock<Box<[BlockLightShapeProps]>> = OnceLock::new();

/// O(1) cached lookup of full MC 26.3 optical + directional `VoxelShape` properties
/// for any `VanillaBlockState(0..=35722)`.
#[inline]
pub fn vanilla_light_shape_props(state: BlockState) -> BlockLightShapeProps {
    let table = VANILLA_SHAPE_PROPS_CACHE.get_or_init(|| {
        let len = usize::try_from(MAX_VANILLA_BLOCK_STATE).unwrap_or(0) + 1;
        let mut vec = Vec::with_capacity(len);
        for raw in 0..len {
            vec.push(compute_vanilla_light_shape_props(VanillaBlockState(
                raw as u32,
            )));
        }
        vec.into_boxed_slice()
    });
    table
        .get(state.0 as usize)
        .copied()
        .unwrap_or(BlockLightShapeProps::OPAQUE)
}

#[derive(Clone, Copy)]
enum OcclusionShapeSource {
    None,
    Outline,
    Collision,
}

fn occlusion_shape_source(vs: VanillaBlockState) -> OcclusionShapeSource {
    if (blocks::state_flags(vs) & FLAG_CAN_OCCLUDE) == 0 {
        return OcclusionShapeSource::None;
    }
    let Some(block_id) = blocks::state_to_block(vs) else {
        return OcclusionShapeSource::None;
    };
    let Some(meta) = blocks::block_meta(block_id) else {
        return OcclusionShapeSource::None;
    };
    let name = meta.name;
    match name {
        "lectern" | "sculk_shrieker" => OcclusionShapeSource::Collision,
        "daylight_detector"
        | "enchanting_table"
        | "end_portal_frame"
        | "farmland"
        | "dirt_path"
        | "sculk_sensor"
        | "calibrated_sculk_sensor"
        | "snow"
        | "stonecutter"
        | "piston_head" => OcclusionShapeSource::Outline,
        "piston" | "sticky_piston" => {
            if blocks::get_property(vs, "extended") == Some("true") {
                OcclusionShapeSource::Outline
            } else {
                OcclusionShapeSource::None
            }
        }
        _ if name.ends_with("_slab") => {
            if blocks::get_property(vs, "type") != Some("double") {
                OcclusionShapeSource::Outline
            } else {
                OcclusionShapeSource::None
            }
        }
        _ if name.ends_with("_stairs") => OcclusionShapeSource::Outline,
        _ if name.ends_with("_shelf") && name != "chiseled_bookshelf" => {
            OcclusionShapeSource::Outline
        }
        _ => OcclusionShapeSource::None,
    }
}

/// Computes `(use_shape_occlusion, face_occlusion_masks)` for any canonical MC 26.3 state.
pub fn shape_face_masks_for_vanilla_state(vs: VanillaBlockState) -> (bool, [u64; 6]) {
    let shape_indices = match occlusion_shape_source(vs) {
        OcclusionShapeSource::None => return (false, [0; 6]),
        OcclusionShapeSource::Outline => blocks::outline_shapes(vs),
        OcclusionShapeSource::Collision => blocks::collision_shapes(vs),
    };
    let mut masks = [0_u64; 6];
    let eps = 1e-4_f32;
    for &idx in shape_indices {
        let Some(b) = blocks::shape_box(idx) else {
            continue;
        };
        let [x0, y0, z0] = b.min;
        let [x1, y1, z1] = b.max;
        let on_down = y0 <= eps;
        let on_up = y1 >= 1.0 - eps;
        let on_north = z0 <= eps;
        let on_south = z1 >= 1.0 - eps;
        let on_west = x0 <= eps;
        let on_east = x1 >= 1.0 - eps;
        if !(on_down || on_up || on_north || on_south || on_west || on_east) {
            continue;
        }
        for iv in 0..8_u32 {
            let v_lo = (iv as f32) * 0.125 + eps;
            let v_hi = ((iv + 1) as f32) * 0.125 - eps;
            for iu in 0..8_u32 {
                let u_lo = (iu as f32) * 0.125 + eps;
                let u_hi = ((iu + 1) as f32) * 0.125 - eps;
                let bit = 1_u64 << (iv * 8 + iu);
                if (on_down || on_up) && x0 <= u_lo && x1 >= u_hi && z0 <= v_lo && z1 >= v_hi {
                    if on_down {
                        masks[LightDirection::Down as usize] |= bit;
                    }
                    if on_up {
                        masks[LightDirection::Up as usize] |= bit;
                    }
                }
                if (on_north || on_south) && x0 <= u_lo && x1 >= u_hi && y0 <= v_lo && y1 >= v_hi {
                    if on_north {
                        masks[LightDirection::North as usize] |= bit;
                    }
                    if on_south {
                        masks[LightDirection::South as usize] |= bit;
                    }
                }
                if (on_west || on_east) && z0 <= u_lo && z1 >= u_hi && y0 <= v_lo && y1 >= v_hi {
                    if on_west {
                        masks[LightDirection::West as usize] |= bit;
                    }
                    if on_east {
                        masks[LightDirection::East as usize] |= bit;
                    }
                }
            }
        }
    }
    (true, masks)
}

fn compute_vanilla_light_shape_props(vs: VanillaBlockState) -> BlockLightShapeProps {
    let opacity = blocks::opacity(vs).min(MAX_LIGHT_LEVEL);
    let emission = blocks::luminance(vs).min(MAX_LIGHT_LEVEL);
    let (use_shape_occlusion, face_occlusion_masks) = shape_face_masks_for_vanilla_state(vs);
    BlockLightShapeProps {
        opacity,
        emission,
        use_shape_occlusion,
        face_occlusion_masks,
    }
}

/// MC 26.3 `ChunkSkyLightSources` (`256`-column `lowest_source_y` heightmap).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkSkyLightSources {
    min_y: i32,
    lowest_source_y: [i32; 256],
}

impl ChunkSkyLightSources {
    pub const NEGATIVE_INFINITY: i32 = i32::MIN;

    pub fn new(world_min_y: i32) -> Self {
        let min_y = world_min_y - 1;
        Self {
            min_y,
            lowest_source_y: [min_y; 256],
        }
    }

    #[inline]
    pub const fn is_edge_occluded(
        top_state: BlockLightShapeProps,
        bottom_state: BlockLightShapeProps,
    ) -> bool {
        if bottom_state.opacity != 0 {
            true
        } else {
            top_state.shape_occludes(bottom_state, LightDirection::Down)
        }
    }

    #[inline]
    pub fn get_lowest_source_y(&self, x: u8, z: u8) -> i32 {
        let val = self.lowest_source_y[(usize::from(z & 15) << 4) | usize::from(x & 15)];
        self.extend_sources_below_world(val)
    }

    #[inline]
    pub fn get_highest_lowest_source_y(&self) -> i32 {
        let max_val = self
            .lowest_source_y
            .iter()
            .copied()
            .max()
            .unwrap_or(self.min_y);
        self.extend_sources_below_world(max_val)
    }

    #[inline]
    const fn extend_sources_below_world(&self, val: i32) -> i32 {
        if val <= self.min_y {
            Self::NEGATIVE_INFINITY
        } else {
            val
        }
    }

    pub fn fill_from_chunk(
        &mut self,
        store: &ChunkStore,
        chunk: ChunkPos,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) {
        let Some(sections) = store.chunk_section_views(chunk) else {
            self.lowest_source_y.fill(self.min_y);
            return;
        };
        let world_min_y = store.geometry().min_y;
        self.fill_from_sections(world_min_y, &sections, props_fn);
    }

    pub fn fill_from_sections(
        &mut self,
        world_min_y: i32,
        sections: &[ChunkSectionView<'_>],
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) {
        self.min_y = world_min_y - 1;
        let top_section_index = sections
            .iter()
            .rposition(|view| !matches!(view, ChunkSectionView::SingleValue(s) if s.0 == 0));
        let Some(top_sec_idx) = top_section_index else {
            self.lowest_source_y.fill(self.min_y);
            return;
        };

        // Only the two vertical faces affect the first sky blocker.
        // A nonzero opacity always closes the upper edge. Avoid expanding
        // four horizontal faces and the emission level at every cell.
        let mut sec_buf = vec![(0_u64, 0_u64); SECTION_CELLS];
        let mut top_down = [0_u64; 256];
        let mut lowest = [self.min_y; 256];
        let mut resolved = [false; 256];

        for sec_idx in (0..=top_sec_idx).rev() {
            // Deeper sections cannot change an already occluded column.
            if resolved.iter().all(|&done| done) {
                break;
            }
            let sec_bottom_y = world_min_y + (sec_idx as i32) * 16;
            let view = sections[sec_idx];
            if let ChunkSectionView::SingleValue(s) = view
                && s.0 == 0
            {
                for col in 0..256_usize {
                    if !resolved[col] {
                        if top_down[col] == u64::MAX {
                            lowest[col] = sec_bottom_y + 16;
                            resolved[col] = true;
                        } else {
                            top_down[col] = 0;
                        }
                    }
                }
                continue;
            }

            unpack_section_props(&mut sec_buf, view, (u64::MAX, 0), |state| {
                let p = props_fn(state);
                if p.opacity != 0 {
                    (u64::MAX, 0)
                } else if p.use_shape_occlusion {
                    (
                        p.face_occlusion_masks[LightDirection::Up as usize],
                        p.face_occlusion_masks[LightDirection::Down as usize],
                    )
                } else {
                    (0, 0)
                }
            });
            for ly in (0..16_usize).rev() {
                let top_y = sec_bottom_y + (ly as i32) + 1;
                let row_base = ly << 8;
                for col in 0..256_usize {
                    if resolved[col] {
                        continue;
                    }
                    let (up, down) = sec_buf[row_base | col];
                    if face_shape_occludes(top_down[col], up) {
                        lowest[col] = top_y;
                        resolved[col] = true;
                    } else {
                        top_down[col] = down;
                    }
                }
            }
        }

        // Check bottom-most edge (world_min_y -> world_min_y - 1 AIR).
        for col in 0..256_usize {
            if !resolved[col] && top_down[col] == u64::MAX {
                lowest[col] = world_min_y;
            }
        }
        self.lowest_source_y = lowest;
    }

    pub fn update(
        &mut self,
        store: &ChunkStore,
        chunk: ChunkPos,
        local_x: u8,
        y: i32,
        local_z: u8,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> bool {
        let upper_edge_y = y + 1;
        let idx = (usize::from(local_z & 15) << 4) | usize::from(local_x & 15);
        let current_lowest = self.lowest_source_y[idx];
        if upper_edge_y < current_lowest {
            return false;
        }
        let world_x = (chunk.x << 4) + i32::from(local_x & 15);
        let world_z = (chunk.z << 4) + i32::from(local_z & 15);
        let top_state = get_store_props_at(store, world_x, y + 1, world_z, props_fn);
        let mid_state = get_store_props_at(store, world_x, y, world_z, props_fn);

        if Self::is_edge_occluded(top_state, mid_state) {
            if y + 1 > current_lowest {
                self.lowest_source_y[idx] = y + 1;
                return true;
            }
        } else if y + 1 == current_lowest {
            self.lowest_source_y[idx] =
                self.find_lowest_source_below(store, world_x, y, world_z, mid_state, props_fn);
            return true;
        }

        let bot_state = get_store_props_at(store, world_x, y - 1, world_z, props_fn);
        if Self::is_edge_occluded(mid_state, bot_state) {
            if y > current_lowest {
                self.lowest_source_y[idx] = y;
                return true;
            }
        } else if y == current_lowest {
            self.lowest_source_y[idx] =
                self.find_lowest_source_below(store, world_x, y - 1, world_z, bot_state, props_fn);
            return true;
        }

        false
    }

    fn find_lowest_source_below(
        &self,
        store: &ChunkStore,
        world_x: i32,
        start_y: i32,
        world_z: i32,
        start_state: BlockLightShapeProps,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> i32 {
        let mut top_y = start_y;
        let mut top_state = start_state;
        let mut bottom_y = start_y - 1;
        while bottom_y >= self.min_y {
            let bottom_state = get_store_props_at(store, world_x, bottom_y, world_z, props_fn);
            if Self::is_edge_occluded(top_state, bottom_state) {
                return top_y;
            }
            top_state = bottom_state;
            top_y = bottom_y;
            bottom_y -= 1;
        }
        self.min_y
    }
}

#[inline]
fn get_store_props_at(
    store: &ChunkStore,
    x: i32,
    y: i32,
    z: i32,
    props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
) -> BlockLightShapeProps {
    let geom = store.geometry();
    let max_y = geom.min_y + i32::from(geom.height);
    if y < geom.min_y || y >= max_y {
        return BlockLightShapeProps::TRANSPARENT;
    }
    match store.block(BlockPos { x, y, z }) {
        Ok(st) => props_fn(st),
        Err(_) => BlockLightShapeProps::OPAQUE,
    }
}

/// Nibble-packed sky and block lighting for one `16 x (section_count * 16) x 16` chunk column
/// (layer `0` = bottom padding below `min_y`, layers `1..=section_count` = chunk sections,
/// layer `section_count + 1` = top padding above `min_y + section_count * 16 - 1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkLightData {
    min_y: i32,
    section_count: usize,
    sky_y_mask: u32,
    block_y_mask: u32,
    empty_sky_y_mask: u32,
    empty_block_y_mask: u32,
    sky_arrays: Vec<[u8; LIGHT_LAYER_BYTES]>,
    block_arrays: Vec<[u8; LIGHT_LAYER_BYTES]>,
}

impl ChunkLightData {
    #[allow(clippy::too_many_arguments)]
    pub fn from_raw_layers(
        min_y: i32,
        section_count: usize,
        sky_y_mask: u32,
        block_y_mask: u32,
        empty_sky_y_mask: u32,
        empty_block_y_mask: u32,
        sky_arrays: Vec<[u8; LIGHT_LAYER_BYTES]>,
        block_arrays: Vec<[u8; LIGHT_LAYER_BYTES]>,
    ) -> Self {
        Self {
            min_y,
            section_count,
            sky_y_mask,
            block_y_mask,
            empty_sky_y_mask,
            empty_block_y_mask,
            sky_arrays,
            block_arrays,
        }
    }

    #[inline]
    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    #[inline]
    pub fn section_count(&self) -> usize {
        self.section_count
    }

    #[inline]
    pub fn layer_count(&self) -> usize {
        self.section_count + 2
    }

    #[inline]
    pub fn all_layers_mask(&self) -> u32 {
        all_layers_mask_for(self.section_count)
    }

    pub fn sky_y_mask(&self) -> u32 {
        self.sky_y_mask
    }

    pub fn block_y_mask(&self) -> u32 {
        self.block_y_mask
    }

    pub fn empty_sky_y_mask(&self) -> u32 {
        self.empty_sky_y_mask
    }

    pub fn empty_block_y_mask(&self) -> u32 {
        self.empty_block_y_mask
    }

    /// Mask order matching `ironleaf_java::chunk_semantics::LightInput`:
    /// `[sky_y_mask, block_y_mask, empty_sky_y_mask, empty_block_y_mask]`.
    pub fn masks(&self) -> [u32; 4] {
        [
            self.sky_y_mask,
            self.block_y_mask,
            self.empty_sky_y_mask,
            self.empty_block_y_mask,
        ]
    }

    pub fn sky_arrays(&self) -> &[[u8; LIGHT_LAYER_BYTES]] {
        &self.sky_arrays
    }

    pub fn block_arrays(&self) -> &[[u8; LIGHT_LAYER_BYTES]] {
        &self.block_arrays
    }

    /// Returns the 2048-byte `DataLayer` for `layer` in `0..self.layer_count()`, or `None` if empty.
    pub fn sky_layer(&self, layer: usize) -> Option<&[u8; LIGHT_LAYER_BYTES]> {
        lookup_layer(self.sky_y_mask, &self.sky_arrays, layer, self.layer_count())
    }

    /// Returns the 2048-byte `DataLayer` for `layer` in `0..self.layer_count()`, or `None` if empty.
    pub fn block_layer(&self, layer: usize) -> Option<&[u8; LIGHT_LAYER_BYTES]> {
        lookup_layer(
            self.block_y_mask,
            &self.block_arrays,
            layer,
            self.layer_count(),
        )
    }

    /// Reads sky light `[0, 15]` at an explicit layer `0..self.layer_count()` and local `(x, ly, z)`.
    pub fn sky_layer_light(&self, layer: usize, x: u8, local_y: u8, z: u8) -> u8 {
        read_layer_nibble(
            self.sky_y_mask,
            &self.sky_arrays,
            layer,
            self.layer_count(),
            x,
            local_y,
            z,
        )
    }

    /// Reads block light `[0, 15]` at an explicit layer `0..self.layer_count()` and local `(x, ly, z)`.
    pub fn block_layer_light(&self, layer: usize, x: u8, local_y: u8, z: u8) -> u8 {
        read_layer_nibble(
            self.block_y_mask,
            &self.block_arrays,
            layer,
            self.layer_count(),
            x,
            local_y,
            z,
        )
    }

    /// Reads the sky light level `[0, 15]` at chunk-local `(x, y, z)`.
    pub fn sky_light(&self, x: u8, y: i32, z: u8) -> u8 {
        read_chunk_nibble(
            self.sky_y_mask,
            &self.sky_arrays,
            self.min_y,
            self.section_count,
            x,
            y,
            z,
        )
    }

    /// Reads the block light level `[0, 15]` at chunk-local `(x, y, z)`.
    pub fn block_light(&self, x: u8, y: i32, z: u8) -> u8 {
        read_chunk_nibble(
            self.block_y_mask,
            &self.block_arrays,
            self.min_y,
            self.section_count,
            x,
            y,
            z,
        )
    }

    /// Exact heap byte footprint of the stored non-empty light arrays.
    pub fn resident_memory_bytes(&self) -> usize {
        (self.sky_arrays.capacity() + self.block_arrays.capacity()) * LIGHT_LAYER_BYTES
    }

    /// Compute full sky and block lighting for one isolated chunk in `ChunkStore`
    /// (supports any dimension geometry: 24-section Overworld or 16-section Nether/End).
    pub fn compute_from_chunk(
        store: &ChunkStore,
        position: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Self> {
        let geometry = store.geometry();
        Self::compute_from_chunk_for_sky(store, position, geometry.has_skylight, props_fn)
    }

    /// Compute full sky and block lighting for one isolated chunk with an explicit
    /// `has_sky_light` flag (`false` for Nether so `sky_light` stays `0` everywhere).
    pub fn compute_from_chunk_for_sky(
        store: &ChunkStore,
        position: ChunkPos,
        has_sky_light: bool,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Self> {
        Self::compute_from_chunk_for_sky_with_shapes(store, position, has_sky_light, |st| {
            BlockLightShapeProps::from(props_fn(st))
        })
    }

    /// Shape-aware variant of `compute_from_chunk`.
    pub fn compute_from_chunk_with_shapes(
        store: &ChunkStore,
        position: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Option<Self> {
        let geometry = store.geometry();
        Self::compute_from_chunk_for_sky_with_shapes(
            store,
            position,
            geometry.has_skylight,
            props_fn,
        )
    }

    /// Shape-aware variant of `compute_from_chunk_for_sky`.
    pub fn compute_from_chunk_for_sky_with_shapes(
        store: &ChunkStore,
        position: ChunkPos,
        has_sky_light: bool,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Option<Self> {
        let sections = store.chunk_section_views(position)?;
        Some(Self::compute_from_section_slice_for_sky_with_shapes(
            store.geometry().min_y,
            &sections,
            has_sky_light,
            &props_fn,
        ))
    }

    /// Compute full sky and block lighting across a 3x3 chunk neighborhood in `ChunkStore`
    /// (`48 x padded_height x 48` buffer), eliminating chunk-edge seams for both sky and block light.
    pub fn compute_with_neighbors(
        store: &ChunkStore,
        center: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Self> {
        let geometry = store.geometry();
        Self::compute_with_neighbors_for_sky(store, center, geometry.has_skylight, props_fn)
    }

    /// Compute full sky and block lighting across a 3x3 chunk neighborhood with an explicit
    /// `has_sky_light` flag. Unloaded neighbor chunks are treated as opaque.
    pub fn compute_with_neighbors_for_sky(
        store: &ChunkStore,
        center: ChunkPos,
        has_sky_light: bool,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Self> {
        Self::compute_with_neighbors_for_sky_with_shapes(store, center, has_sky_light, |st| {
            BlockLightShapeProps::from(props_fn(st))
        })
    }

    /// Shape-aware variant of `compute_with_neighbors`.
    pub fn compute_with_neighbors_with_shapes(
        store: &ChunkStore,
        center: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Option<Self> {
        let geometry = store.geometry();
        Self::compute_with_neighbors_for_sky_with_shapes(
            store,
            center,
            geometry.has_skylight,
            props_fn,
        )
    }

    /// Shape-aware variant of `compute_with_neighbors_for_sky`.
    pub fn compute_with_neighbors_for_sky_with_shapes(
        store: &ChunkStore,
        center: ChunkPos,
        has_sky_light: bool,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Option<Self> {
        if !store.is_loaded(center) {
            return None;
        }
        let has_loaded_neighbor = (-1_i32..=1).any(|dz| {
            (-1_i32..=1).any(|dx| {
                (dx != 0 || dz != 0)
                    && store.is_loaded(ChunkPos {
                        x: center.x + dx,
                        z: center.z + dz,
                    })
            })
        });
        if !has_loaded_neighbor {
            return Self::compute_from_chunk_for_sky_with_shapes(
                store,
                center,
                has_sky_light,
                props_fn,
            );
        }

        let geometry = store.geometry();
        let min_y = geometry.min_y;
        let section_count = geometry.section_count;
        let padded_height_cells = (section_count + 2) * 16;
        let mut cell_codes =
            vec![u16::from(BlockLightProps::OPAQUE.opacity); PAD_LAYER_CELLS * padded_height_cells];
        let mut palette = ShapeCodeTable::new();
        let mut has_emission = false;

        for dz in -1_i32..=1 {
            for dx in -1_i32..=1 {
                let n_pos = ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                };
                let Some(sections) = store.chunk_section_views(n_pos) else {
                    continue;
                };
                let base_gx = ((dx + 1) as usize) * 16;
                let base_gz = ((dz + 1) as usize) * 16;

                // Layer 0 (y_off 0..16) and Top Layer (y_off 16+sec*16..padded_height) are AIR for loaded chunks.
                for y_off in 0..16_usize {
                    let y_base = y_off * PAD_LAYER_CELLS;
                    for lz in 0..16_usize {
                        let row = y_base + (base_gz + lz) * PAD_COL_STRIDE + base_gx;
                        cell_codes[row..row + 16].fill(0);
                    }
                }
                let top_base_y = 16 + section_count * 16;
                for y_off in top_base_y..padded_height_cells {
                    let y_base = y_off * PAD_LAYER_CELLS;
                    for lz in 0..16_usize {
                        let row = y_base + (base_gz + lz) * PAD_COL_STRIDE + base_gx;
                        cell_codes[row..row + 16].fill(0);
                    }
                }

                for (sec_idx, &view) in sections.iter().enumerate() {
                    let sec_y_base = 16 + sec_idx * 16;
                    if fill_padded_section_codes(
                        &mut cell_codes,
                        sec_y_base,
                        base_gx,
                        base_gz,
                        view,
                        &props_fn,
                        &mut palette,
                    ) {
                        has_emission = true;
                    }
                }
            }
        }

        Some(compute_padded_3x3_cells(
            min_y,
            section_count,
            has_sky_light,
            &cell_codes,
            &palette,
            has_emission,
        ))
    }

    /// Compute full sky and block lighting directly from 24 Overworld paletted `ChunkSectionView`s.
    pub fn compute_from_sections(
        sections: &[ChunkSectionView<'_>; CHUNK_SECTION_COUNT],
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Self {
        Self::compute_from_section_slice_for_sky(CHUNK_MIN_Y, sections, true, &props_fn)
    }

    /// Compute full sky and block lighting from any `section_count` slice (`16` or `24`).
    pub fn compute_from_section_slice(
        min_y: i32,
        sections: &[ChunkSectionView<'_>],
        props_fn: &impl Fn(BlockState) -> BlockLightProps,
    ) -> Self {
        Self::compute_from_section_slice_for_sky(
            min_y,
            sections,
            default_has_sky_light(min_y, sections.len()),
            props_fn,
        )
    }

    /// Compute full sky and block lighting from a section slice with an explicit `has_sky_light` flag.
    pub fn compute_from_section_slice_for_sky(
        min_y: i32,
        sections: &[ChunkSectionView<'_>],
        has_sky_light: bool,
        props_fn: &impl Fn(BlockState) -> BlockLightProps,
    ) -> Self {
        Self::compute_from_section_slice_for_sky_with_shapes(
            min_y,
            sections,
            has_sky_light,
            &|st| BlockLightShapeProps::from(props_fn(st)),
        )
    }

    /// Shape-aware variant of `compute_from_section_slice_for_sky`.
    pub fn compute_from_section_slice_for_sky_with_shapes(
        min_y: i32,
        sections: &[ChunkSectionView<'_>],
        has_sky_light: bool,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Self {
        Self::compute_sections(min_y, sections, has_sky_light, props_fn, None)
    }

    fn compute_sections(
        min_y: i32,
        sections: &[ChunkSectionView<'_>],
        has_sky_light: bool,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
        sources: Option<&mut ChunkSkyLightSources>,
    ) -> Self {
        let section_count = sections.len();
        let padded_height_cells = (section_count + 2) * 16;
        let mut cell_codes = vec![0_u16; padded_height_cells * 256];
        let mut palette = ShapeCodeTable::new();
        let mut has_emission = false;

        for (sec_idx, &view) in sections.iter().enumerate() {
            let base = (sec_idx + 1) * SECTION_CELLS;
            let dst = &mut cell_codes[base..base + SECTION_CELLS];
            if fill_section_codes(dst, view, props_fn, &mut palette) {
                has_emission = true;
            }
        }

        compute_from_cell_codes(
            min_y,
            section_count,
            has_sky_light,
            &cell_codes,
            &palette,
            has_emission,
            sources,
        )
    }

    /// Compute full sky and block lighting from a custom `(x, y, z)` Overworld property sampler.
    pub fn compute_from_sampler(sampler: impl Fn(u8, i32, u8) -> BlockLightProps) -> Self {
        Self::compute_from_sampler_for_sky(DimensionGeometry::OVERWORLD, true, sampler)
    }

    /// Compute full sky and block lighting from a custom `(x, y, z)` sampler for any geometry.
    pub fn compute_from_sampler_with_geometry(
        geometry: DimensionGeometry,
        sampler: impl Fn(u8, i32, u8) -> BlockLightProps,
    ) -> Self {
        Self::compute_from_sampler_for_sky(geometry, geometry.has_skylight, sampler)
    }

    /// Compute full sky and block lighting from a custom `(x, y, z)` sampler with explicit `has_sky_light`.
    pub fn compute_from_sampler_for_sky(
        geometry: DimensionGeometry,
        has_sky_light: bool,
        sampler: impl Fn(u8, i32, u8) -> BlockLightProps,
    ) -> Self {
        Self::compute_from_sampler_with_shapes(geometry, has_sky_light, |x, y, z| {
            BlockLightShapeProps::from(sampler(x, y, z))
        })
    }

    /// Shape-aware variant of `compute_from_sampler_for_sky`.
    pub fn compute_from_sampler_with_shapes(
        geometry: DimensionGeometry,
        has_sky_light: bool,
        sampler: impl Fn(u8, i32, u8) -> BlockLightShapeProps,
    ) -> Self {
        let height_cells = geometry.section_count * 16;
        let padded_height_cells = (geometry.section_count + 2) * 16;
        let mut cell_codes = vec![0_u16; padded_height_cells * 256];
        let mut palette = ShapeCodeTable::new();
        let mut has_emission = false;
        for y_off in 0..height_cells {
            let y = geometry.min_y + y_off as i32;
            let y_base = (y_off + 16) << 8;
            for z in 0..16_u8 {
                let z_base = y_base | (usize::from(z) << 4);
                for x in 0..16_u8 {
                    let props = sampler(x, y, z);
                    if props.emission > 0 {
                        has_emission = true;
                    }
                    cell_codes[z_base | usize::from(x)] = palette.intern(props);
                }
            }
        }
        compute_from_cell_codes(
            geometry.min_y,
            geometry.section_count,
            has_sky_light,
            &cell_codes,
            &palette,
            has_emission,
            None,
        )
    }
}

/// Recompute lighting for a resident chunk after block edits or torch placements.
pub fn relight_chunk(
    store: &ChunkStore,
    position: ChunkPos,
    props_fn: impl Fn(BlockState) -> BlockLightProps,
) -> Option<ChunkLightData> {
    ChunkLightData::compute_from_chunk(store, position, props_fn)
}

/// Shape-aware variant of `relight_chunk`.
pub fn relight_chunk_with_shapes(
    store: &ChunkStore,
    position: ChunkPos,
    props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
) -> Option<ChunkLightData> {
    ChunkLightData::compute_from_chunk_with_shapes(store, position, props_fn)
}

#[inline]
const fn default_has_sky_light(min_y: i32, section_count: usize) -> bool {
    !(min_y == 0 && section_count == 16)
}

#[inline]
const fn all_layers_mask_for(section_count: usize) -> u32 {
    let layers = section_count + 2;
    if layers >= 32 {
        u32::MAX
    } else {
        (1_u32 << layers) - 1
    }
}

/// Compact per-buffer table mapping `u16` cell codes to `BlockLightShapeProps`.
/// Codes `< 256` represent `use_shape_occlusion = false` directly (`opacity | (emission << 4)`).
/// Codes `>= 256` index into `shapes[code - 256]`.
struct ShapeCodeTable {
    shapes: Vec<BlockLightShapeProps>,
    map: HashMap<(u8, u8, [u64; 6]), u16>,
}

impl ShapeCodeTable {
    fn new() -> Self {
        Self {
            shapes: Vec::new(),
            map: HashMap::new(),
        }
    }

    #[inline]
    fn intern(&mut self, props: BlockLightShapeProps) -> u16 {
        let opacity = props.opacity.min(MAX_LIGHT_LEVEL);
        let emission = props.emission.min(MAX_LIGHT_LEVEL);
        if !props.use_shape_occlusion {
            return u16::from(opacity) | (u16::from(emission) << 4);
        }
        let key = (opacity, emission, props.face_occlusion_masks);
        if let Some(&code) = self.map.get(&key) {
            return code;
        }
        let code = 256_u16.saturating_add(self.shapes.len() as u16);
        self.shapes.push(BlockLightShapeProps {
            opacity,
            emission,
            use_shape_occlusion: true,
            face_occlusion_masks: props.face_occlusion_masks,
        });
        self.map.insert(key, code);
        code
    }

    #[inline]
    fn decode(&self, code: u16) -> BlockLightShapeProps {
        if code < 256 {
            BlockLightShapeProps {
                opacity: (code & 0x0f) as u8,
                emission: ((code >> 4) & 0x0f) as u8,
                use_shape_occlusion: false,
                face_occlusion_masks: [0; 6],
            }
        } else {
            self.shapes
                .get((code - 256) as usize)
                .copied()
                .unwrap_or(BlockLightShapeProps::OPAQUE)
        }
    }

    #[inline]
    fn opacity_of(code: u16, shapes: &[BlockLightShapeProps]) -> u8 {
        if code < 256 {
            (code & 0x0f) as u8
        } else {
            shapes
                .get((code - 256) as usize)
                .map_or(MAX_LIGHT_LEVEL, |p| p.opacity)
        }
    }

    #[inline]
    fn emission_of(code: u16) -> u8 {
        if code < 256 {
            ((code >> 4) & 0x0f) as u8
        } else {
            0
        }
    }
}

fn unpack_section_props<T: Copy>(
    dst: &mut [T],
    view: ChunkSectionView<'_>,
    opaque: T,
    props_fn: impl Fn(BlockState) -> T,
) {
    match view {
        ChunkSectionView::SingleValue(state) => {
            dst.fill(props_fn(state));
        }
        ChunkSectionView::Indirect {
            palette,
            bits_per_entry,
            data,
            ..
        } => {
            let mut pal = [opaque; 256];
            for (i, &state) in palette.iter().enumerate() {
                if let Some(slot) = pal.get_mut(i) {
                    *slot = props_fn(state);
                }
            }
            let bits = usize::from(bits_per_entry);
            let lanes = 64 / bits;
            let mask = (1_u64 << bits) - 1;
            let mut out_idx = 0_usize;
            for &word in data {
                if out_idx >= SECTION_CELLS {
                    break;
                }
                let mut w = word;
                let count = (SECTION_CELLS - out_idx).min(lanes);
                for _ in 0..count {
                    let pi = (w & mask) as usize;
                    w >>= bits;
                    dst[out_idx] = pal.get(pi).copied().unwrap_or(opaque);
                    out_idx += 1;
                }
            }
        }
        ChunkSectionView::Direct { data, .. } => {
            let mut last: Option<(BlockState, T)> = None;
            for (cell_idx, &state) in data.iter().enumerate() {
                let props = match last {
                    Some((prev_state, prev_props)) if prev_state == state => prev_props,
                    _ => {
                        let p = props_fn(state);
                        last = Some((state, p));
                        p
                    }
                };
                dst[cell_idx] = props;
            }
        }
    }
}

fn fill_section_codes(
    dst: &mut [u16],
    view: ChunkSectionView<'_>,
    props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    table: &mut ShapeCodeTable,
) -> bool {
    let mut has_emission = false;
    match view {
        ChunkSectionView::SingleValue(state) => {
            let props = props_fn(state);
            if props.emission > 0 {
                has_emission = true;
            }
            let code = table.intern(props);
            dst.fill(code);
        }
        ChunkSectionView::Indirect {
            palette,
            bits_per_entry,
            data,
            ..
        } => {
            let mut pal_codes = [0_u16; 256];
            for (i, &state) in palette.iter().enumerate() {
                let props = props_fn(state);
                if props.emission > 0 {
                    has_emission = true;
                }
                if let Some(slot) = pal_codes.get_mut(i) {
                    *slot = table.intern(props);
                }
            }
            let bits = usize::from(bits_per_entry);
            let lanes = 64 / bits;
            let mask = (1_u64 << bits) - 1;
            let mut out_idx = 0_usize;
            for &word in data {
                if out_idx >= SECTION_CELLS {
                    break;
                }
                let mut w = word;
                let count = (SECTION_CELLS - out_idx).min(lanes);
                for _ in 0..count {
                    let pi = (w & mask) as usize;
                    w >>= bits;
                    dst[out_idx] = pal_codes.get(pi).copied().unwrap_or(0);
                    out_idx += 1;
                }
            }
        }
        ChunkSectionView::Direct { data, .. } => {
            let mut last: Option<(BlockState, u16)> = None;
            for (cell_idx, &state) in data.iter().enumerate() {
                let code = match last {
                    Some((prev_state, prev_code)) if prev_state == state => prev_code,
                    _ => {
                        let props = props_fn(state);
                        if props.emission > 0 {
                            has_emission = true;
                        }
                        let code = table.intern(props);
                        last = Some((state, code));
                        code
                    }
                };
                dst[cell_idx] = code;
            }
        }
    }
    has_emission
}

fn fill_padded_section_codes(
    padded_codes: &mut [u16],
    sec_y_base: usize,
    base_gx: usize,
    base_gz: usize,
    view: ChunkSectionView<'_>,
    props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    table: &mut ShapeCodeTable,
) -> bool {
    let mut sec_buf = [0_u16; SECTION_CELLS];
    let has_emission = fill_section_codes(&mut sec_buf, view, props_fn, table);
    for ly in 0..16_usize {
        let dst_y_base = (sec_y_base + ly) * PAD_LAYER_CELLS;
        let src_y_base = ly << 8;
        for lz in 0..16_usize {
            let dst_row = dst_y_base + (base_gz + lz) * PAD_COL_STRIDE + base_gx;
            let src_row = src_y_base | (lz << 4);
            padded_codes[dst_row..dst_row + 16].copy_from_slice(&sec_buf[src_row..src_row + 16]);
        }
    }
    has_emission
}

#[inline]
fn lookup_layer(
    mask: u32,
    arrays: &[[u8; LIGHT_LAYER_BYTES]],
    layer: usize,
    layer_count: usize,
) -> Option<&[u8; LIGHT_LAYER_BYTES]> {
    if layer >= layer_count {
        return None;
    }
    let bit = 1_u32 << layer;
    if mask & bit == 0 {
        return None;
    }
    let idx = (mask & (bit - 1)).count_ones() as usize;
    arrays.get(idx)
}

#[inline]
fn read_layer_nibble(
    mask: u32,
    arrays: &[[u8; LIGHT_LAYER_BYTES]],
    layer: usize,
    layer_count: usize,
    x: u8,
    local_y: u8,
    z: u8,
) -> u8 {
    if x >= 16 || local_y >= 16 || z >= 16 {
        return 0;
    }
    let Some(bytes) = lookup_layer(mask, arrays, layer, layer_count) else {
        return 0;
    };
    let cell_idx = (usize::from(local_y) << 8) | (usize::from(z) << 4) | usize::from(x);
    let byte = bytes[cell_idx >> 1];
    let nibble = cell_idx & 1;
    (byte >> (4 * nibble)) & 0x0f
}

#[inline]
fn read_chunk_nibble(
    mask: u32,
    arrays: &[[u8; LIGHT_LAYER_BYTES]],
    min_y: i32,
    section_count: usize,
    x: u8,
    y: i32,
    z: u8,
) -> u8 {
    let height_cells = (section_count * 16) as i32;
    if x >= 16 || z >= 16 || !(min_y..min_y + height_cells).contains(&y) {
        return 0;
    }
    let y_off = (y - min_y) as usize;
    let layer = (y_off >> 4) + 1;
    read_layer_nibble(
        mask,
        arrays,
        layer,
        section_count + 2,
        x,
        (y_off & 15) as u8,
        z,
    )
}

#[derive(Clone, Copy)]
struct BfsQueueEntry {
    idx: u32,
    target_level: u8,
    dir_mask: u8,
}

fn compute_from_cell_codes(
    min_y: i32,
    section_count: usize,
    has_sky_light: bool,
    cell_codes: &[u16],
    table: &ShapeCodeTable,
    has_emission: bool,
    sources: Option<&mut ChunkSkyLightSources>,
) -> ChunkLightData {
    let padded_height = (section_count + 2) * 16;
    let total_cells = padded_height * 256;
    let mut queue: VecDeque<BfsQueueEntry> = VecDeque::new();

    let (sky_y_mask, empty_sky_y_mask, sky_arrays) = if has_sky_light {
        let mut sky = vec![0_u8; total_cells];
        let mut lowest_sky15_y = [0_u16; 256];

        for (col, lowest_slot) in lowest_sky15_y.iter_mut().enumerate() {
            let mut found = 0_u16;
            let mut top_props = BlockLightShapeProps::TRANSPARENT;
            // Scan chunk sections + Layer 0 boundary (y_off = 16 + sec*16 - 1 down to 16).
            let top_chunk_y = 16 + section_count * 16;
            for y_off in (16..top_chunk_y).rev() {
                let idx = (y_off << 8) | col;
                let bottom_props = table.decode(cell_codes[idx]);
                if ChunkSkyLightSources::is_edge_occluded(top_props, bottom_props) {
                    found = (y_off + 1) as u16;
                    break;
                }
                top_props = bottom_props;
            }
            if found == 0
                && top_props.use_shape_occlusion
                && ChunkSkyLightSources::is_edge_occluded(
                    top_props,
                    BlockLightShapeProps::TRANSPARENT,
                )
            {
                found = 16;
            }
            *lowest_slot = found;
            for y_off in usize::from(found)..padded_height {
                sky[(y_off << 8) | col] = MAX_LIGHT_LEVEL;
            }
        }

        // The sky scan already found the lowest unobstructed block.
        // Strip the lower padding. Zero denotes an unobstructed column,
        // including the face between bedrock height and the lower layer.
        if let Some(sources) = sources {
            sources.lowest_source_y = lowest_sky15_y.map(|v| {
                if v == 0 {
                    sources.min_y
                } else {
                    min_y + i32::from(v) - 16
                }
            });
        }

        for z in 0..16_usize {
            for x in 0..16_usize {
                let col = (z << 4) | x;
                let start_y = usize::from(lowest_sky15_y[col]);
                let n_y = if z > 0 {
                    usize::from(lowest_sky15_y[col - 16])
                } else {
                    0
                };
                let s_y = if z < 15 {
                    usize::from(lowest_sky15_y[col + 16])
                } else {
                    0
                };
                let w_y = if x > 0 {
                    usize::from(lowest_sky15_y[col - 1])
                } else {
                    0
                };
                let e_y = if x < 15 {
                    usize::from(lowest_sky15_y[col + 1])
                } else {
                    0
                };
                let max_neighbor = start_y.max(n_y).max(s_y).max(w_y).max(e_y);
                for y_off in start_y..=max_neighbor.min(padded_height - 1) {
                    let mut mask = 0_u8;
                    if y_off == start_y && y_off > 0 {
                        mask |= LightDirection::Down.bit();
                    }
                    if y_off < n_y {
                        mask |= LightDirection::North.bit();
                    }
                    if y_off < s_y {
                        mask |= LightDirection::South.bit();
                    }
                    if y_off < w_y {
                        mask |= LightDirection::West.bit();
                    }
                    if y_off < e_y {
                        mask |= LightDirection::East.bit();
                    }
                    if mask != 0 {
                        queue.push_back(BfsQueueEntry {
                            idx: ((y_off << 8) | col) as u32,
                            target_level: MAX_LIGHT_LEVEL,
                            dir_mask: mask,
                        });
                    }
                }
            }
        }

        run_light_bfs_16(padded_height, cell_codes, table, &mut sky, &mut queue);
        pack_all_layers(section_count, &sky, true)
    } else {
        (0, 0, Vec::new())
    };

    if !has_emission {
        return ChunkLightData {
            min_y,
            section_count,
            sky_y_mask,
            block_y_mask: 0,
            empty_sky_y_mask,
            empty_block_y_mask: all_layers_mask_for(section_count),
            sky_arrays,
            block_arrays: Vec::new(),
        };
    }

    let mut block = vec![0_u8; total_cells];
    for (idx, &code) in cell_codes.iter().enumerate() {
        let emission = if code < 256 {
            ShapeCodeTable::emission_of(code)
        } else {
            table.decode(code).emission
        };
        if emission > 0 {
            block[idx] = emission;
            if emission > 1 {
                queue.push_back(BfsQueueEntry {
                    idx: idx as u32,
                    target_level: emission,
                    dir_mask: ALL_DIRECTIONS_MASK,
                });
            }
        }
    }
    run_light_bfs_16(padded_height, cell_codes, table, &mut block, &mut queue);

    let (block_y_mask, empty_block_y_mask, block_arrays) =
        pack_all_layers(section_count, &block, false);
    ChunkLightData {
        min_y,
        section_count,
        sky_y_mask,
        block_y_mask,
        empty_sky_y_mask,
        empty_block_y_mask,
        sky_arrays,
        block_arrays,
    }
}

fn compute_padded_3x3_cells(
    min_y: i32,
    section_count: usize,
    has_sky_light: bool,
    padded_codes: &[u16],
    table: &ShapeCodeTable,
    has_emission: bool,
) -> ChunkLightData {
    let padded_height = (section_count + 2) * 16;
    let total_padded = PAD_LAYER_CELLS * padded_height;
    let mut queue: VecDeque<BfsQueueEntry> = VecDeque::new();

    let (sky_y_mask, empty_sky_y_mask, sky_arrays) = if has_sky_light {
        let mut sky = vec![0_u8; total_padded];
        let mut lowest_sky15_y = [padded_height as u16; PAD_LAYER_CELLS];

        let top_chunk_y = 16 + section_count * 16;
        for (col, lowest_slot) in lowest_sky15_y.iter_mut().enumerate() {
            // Check if Top Layer cell is OPAQUE (unloaded neighbor chunk).
            let top_cell = padded_codes[(padded_height - 1) * PAD_LAYER_CELLS + col];
            if ShapeCodeTable::opacity_of(top_cell, &table.shapes) >= MAX_LIGHT_LEVEL {
                *lowest_slot = padded_height as u16;
                continue;
            }
            let mut found = 0_u16;
            let mut top_props = BlockLightShapeProps::TRANSPARENT;
            for y_off in (16..top_chunk_y).rev() {
                let idx = y_off * PAD_LAYER_CELLS + col;
                let bottom_props = table.decode(padded_codes[idx]);
                if ChunkSkyLightSources::is_edge_occluded(top_props, bottom_props) {
                    found = (y_off + 1) as u16;
                    break;
                }
                top_props = bottom_props;
            }
            if found == 0
                && top_props.use_shape_occlusion
                && ChunkSkyLightSources::is_edge_occluded(
                    top_props,
                    BlockLightShapeProps::TRANSPARENT,
                )
            {
                found = 16;
            }
            *lowest_slot = found;
            for y_off in usize::from(found)..padded_height {
                sky[y_off * PAD_LAYER_CELLS + col] = MAX_LIGHT_LEVEL;
            }
        }

        for gz in 0..PAD_WIDTH {
            for gx in 0..PAD_WIDTH {
                let col = gz * PAD_COL_STRIDE + gx;
                let start_y = usize::from(lowest_sky15_y[col]);
                if start_y >= padded_height {
                    continue;
                }
                let n_y = if gz > 0 {
                    usize::from(lowest_sky15_y[col - PAD_COL_STRIDE])
                } else {
                    0
                };
                let s_y = if gz + 1 < PAD_WIDTH {
                    usize::from(lowest_sky15_y[col + PAD_COL_STRIDE])
                } else {
                    0
                };
                let w_y = if gx > 0 {
                    usize::from(lowest_sky15_y[col - 1])
                } else {
                    0
                };
                let e_y = if gx + 1 < PAD_WIDTH {
                    usize::from(lowest_sky15_y[col + 1])
                } else {
                    0
                };
                // Ignore unloaded neighbors (whose lowest_sky15_y == padded_height).
                let n_lim = if n_y >= padded_height { 0 } else { n_y };
                let s_lim = if s_y >= padded_height { 0 } else { s_y };
                let w_lim = if w_y >= padded_height { 0 } else { w_y };
                let e_lim = if e_y >= padded_height { 0 } else { e_y };
                let max_neighbor = start_y.max(n_lim).max(s_lim).max(w_lim).max(e_lim);
                for y_off in start_y..=max_neighbor.min(padded_height - 1) {
                    let mut mask = 0_u8;
                    if y_off == start_y && y_off > 0 {
                        mask |= LightDirection::Down.bit();
                    }
                    if y_off < n_lim {
                        mask |= LightDirection::North.bit();
                    }
                    if y_off < s_lim {
                        mask |= LightDirection::South.bit();
                    }
                    if y_off < w_lim {
                        mask |= LightDirection::West.bit();
                    }
                    if y_off < e_lim {
                        mask |= LightDirection::East.bit();
                    }
                    if mask != 0 {
                        queue.push_back(BfsQueueEntry {
                            idx: (y_off * PAD_LAYER_CELLS + col) as u32,
                            target_level: MAX_LIGHT_LEVEL,
                            dir_mask: mask,
                        });
                    }
                }
            }
        }

        run_light_bfs_48(padded_height, padded_codes, table, &mut sky, &mut queue);
        let center_sky = extract_center_16x16(padded_height, &sky);
        drop(sky);
        pack_all_layers(section_count, &center_sky, true)
    } else {
        (0, 0, Vec::new())
    };

    if !has_emission {
        return ChunkLightData {
            min_y,
            section_count,
            sky_y_mask,
            block_y_mask: 0,
            empty_sky_y_mask,
            empty_block_y_mask: all_layers_mask_for(section_count),
            sky_arrays,
            block_arrays: Vec::new(),
        };
    }

    let mut block = vec![0_u8; total_padded];
    for (idx, &code) in padded_codes.iter().enumerate() {
        let emission = if code < 256 {
            ShapeCodeTable::emission_of(code)
        } else {
            table.decode(code).emission
        };
        if emission > 0 {
            block[idx] = emission;
            if emission > 1 {
                queue.push_back(BfsQueueEntry {
                    idx: idx as u32,
                    target_level: emission,
                    dir_mask: ALL_DIRECTIONS_MASK,
                });
            }
        }
    }
    run_light_bfs_48(padded_height, padded_codes, table, &mut block, &mut queue);
    let center_block = extract_center_16x16(padded_height, &block);
    drop(block);

    let (block_y_mask, empty_block_y_mask, block_arrays) =
        pack_all_layers(section_count, &center_block, false);
    ChunkLightData {
        min_y,
        section_count,
        sky_y_mask,
        block_y_mask,
        empty_sky_y_mask,
        empty_block_y_mask,
        sky_arrays,
        block_arrays,
    }
}

fn extract_center_16x16(padded_height: usize, padded: &[u8]) -> Vec<u8> {
    let mut out = vec![0_u8; padded_height * 256];
    for y_off in 0..padded_height {
        let src_y = y_off * PAD_LAYER_CELLS;
        let dst_y = y_off << 8;
        for lz in 0..16_usize {
            let src_row = src_y + (16 + lz) * PAD_COL_STRIDE + 16;
            let dst_row = dst_y | (lz << 4);
            out[dst_row..dst_row + 16].copy_from_slice(&padded[src_row..src_row + 16]);
        }
    }
    out
}

fn run_light_bfs_16(
    padded_height: usize,
    cell_codes: &[u16],
    table: &ShapeCodeTable,
    levels: &mut [u8],
    queue: &mut VecDeque<BfsQueueEntry>,
) {
    while let Some(entry) = queue.pop_front() {
        let idx = entry.idx as usize;
        let level = levels[idx];
        if level != entry.target_level || level <= 1 {
            continue;
        }
        let x = idx & 15;
        let z = (idx >> 4) & 15;
        let y_off = idx >> 8;
        let from_props = table.decode(cell_codes[idx]);

        let mask = entry.dir_mask;
        if (mask & LightDirection::Down.bit()) != 0 && y_off > 0 {
            relax_neighbor(
                idx - 256,
                level,
                from_props,
                LightDirection::Down,
                cell_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::Up.bit()) != 0 && y_off + 1 < padded_height {
            relax_neighbor(
                idx + 256,
                level,
                from_props,
                LightDirection::Up,
                cell_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::North.bit()) != 0 && z > 0 {
            relax_neighbor(
                idx - 16,
                level,
                from_props,
                LightDirection::North,
                cell_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::South.bit()) != 0 && z < 15 {
            relax_neighbor(
                idx + 16,
                level,
                from_props,
                LightDirection::South,
                cell_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::West.bit()) != 0 && x > 0 {
            relax_neighbor(
                idx - 1,
                level,
                from_props,
                LightDirection::West,
                cell_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::East.bit()) != 0 && x < 15 {
            relax_neighbor(
                idx + 1,
                level,
                from_props,
                LightDirection::East,
                cell_codes,
                table,
                levels,
                queue,
            );
        }
    }
}

fn run_light_bfs_48(
    padded_height: usize,
    padded_codes: &[u16],
    table: &ShapeCodeTable,
    levels: &mut [u8],
    queue: &mut VecDeque<BfsQueueEntry>,
) {
    while let Some(entry) = queue.pop_front() {
        let idx = entry.idx as usize;
        let level = levels[idx];
        if level != entry.target_level || level <= 1 {
            continue;
        }
        let y_off = idx / PAD_LAYER_CELLS;
        let rem = idx - y_off * PAD_LAYER_CELLS;
        let gz = rem / PAD_COL_STRIDE;
        let gx = rem - gz * PAD_COL_STRIDE;
        let from_props = table.decode(padded_codes[idx]);

        let mask = entry.dir_mask;
        if (mask & LightDirection::Down.bit()) != 0 && y_off > 0 {
            relax_neighbor(
                idx - PAD_LAYER_CELLS,
                level,
                from_props,
                LightDirection::Down,
                padded_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::Up.bit()) != 0 && y_off + 1 < padded_height {
            relax_neighbor(
                idx + PAD_LAYER_CELLS,
                level,
                from_props,
                LightDirection::Up,
                padded_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::North.bit()) != 0 && gz > 0 {
            relax_neighbor(
                idx - PAD_COL_STRIDE,
                level,
                from_props,
                LightDirection::North,
                padded_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::South.bit()) != 0 && gz + 1 < PAD_WIDTH {
            relax_neighbor(
                idx + PAD_COL_STRIDE,
                level,
                from_props,
                LightDirection::South,
                padded_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::West.bit()) != 0 && gx > 0 {
            relax_neighbor(
                idx - 1,
                level,
                from_props,
                LightDirection::West,
                padded_codes,
                table,
                levels,
                queue,
            );
        }
        if (mask & LightDirection::East.bit()) != 0 && gx + 1 < PAD_WIDTH {
            relax_neighbor(
                idx + 1,
                level,
                from_props,
                LightDirection::East,
                padded_codes,
                table,
                levels,
                queue,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn relax_neighbor(
    n_idx: usize,
    source_level: u8,
    from_props: BlockLightShapeProps,
    dir: LightDirection,
    cell_codes: &[u16],
    table: &ShapeCodeTable,
    levels: &mut [u8],
    queue: &mut VecDeque<BfsQueueEntry>,
) {
    let to_code = cell_codes[n_idx];
    let to_opacity = ShapeCodeTable::opacity_of(to_code, &table.shapes);
    if to_opacity >= MAX_LIGHT_LEVEL {
        return;
    }
    let next = source_level.saturating_sub(to_opacity.max(1));
    if next <= levels[n_idx] {
        return;
    }
    if from_props.use_shape_occlusion || to_code >= 256 {
        let to_props = table.decode(to_code);
        if from_props.shape_occludes(to_props, dir) {
            return;
        }
    }
    levels[n_idx] = next;
    if next > 1 {
        queue.push_back(BfsQueueEntry {
            idx: n_idx as u32,
            target_level: next,
            dir_mask: dir.opposite().skip_mask(),
        });
    }
}

fn pack_section_nibbles(cells: &[u8]) -> Option<[u8; LIGHT_LAYER_BYTES]> {
    let mut out = [0_u8; LIGHT_LAYER_BYTES];
    let mut non_zero = false;
    for (dst, pair) in out.iter_mut().zip(cells.as_chunks::<2>().0) {
        let byte = (pair[0] & 0x0f) | ((pair[1] & 0x0f) << 4);
        if byte != 0 {
            non_zero = true;
        }
        *dst = byte;
    }
    non_zero.then_some(out)
}

fn pack_all_layers(
    section_count: usize,
    cells: &[u8],
    force_full_top_sky: bool,
) -> (u32, u32, Vec<[u8; LIGHT_LAYER_BYTES]>) {
    let layer_count = section_count + 2;
    let mut present_mask = 0_u32;
    let mut empty_mask = 0_u32;
    let mut arrays = Vec::new();

    for layer in 0..layer_count {
        let bit = 1_u32 << layer;
        if force_full_top_sky && layer + 1 == layer_count {
            present_mask |= bit;
            arrays.push([0xff; LIGHT_LAYER_BYTES]);
            continue;
        }
        let start = layer * SECTION_CELLS;
        if let Some(packed) = pack_section_nibbles(&cells[start..start + SECTION_CELLS]) {
            present_mask |= bit;
            arrays.push(packed);
        } else {
            empty_mask |= bit;
        }
    }

    (present_mask, empty_mask, arrays)
}

// ===========================================================================
// D5: Stateful Incremental Cross-Chunk ChunkLightEngine
// ===========================================================================

/// 2048-byte YZX nibble-packed light section storage matching MC 26.3 `DataLayer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLayer {
    bytes: [u8; LIGHT_LAYER_BYTES],
}

impl DataLayer {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            bytes: [0_u8; LIGHT_LAYER_BYTES],
        }
    }

    #[inline]
    pub const fn filled(level: u8) -> Self {
        let nibble = level & 0x0f;
        let byte = nibble | (nibble << 4);
        Self {
            bytes: [byte; LIGHT_LAYER_BYTES],
        }
    }

    #[inline]
    pub const fn from_bytes(bytes: [u8; LIGHT_LAYER_BYTES]) -> Self {
        Self { bytes }
    }

    #[inline]
    pub const fn as_bytes(&self) -> &[u8; LIGHT_LAYER_BYTES] {
        &self.bytes
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        let idx = ((y & 15) << 8) | ((z & 15) << 4) | (x & 15);
        let byte = self.bytes[idx >> 1];
        (byte >> (4 * (idx & 1))) & 0x0f
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, level: u8) {
        let idx = ((y & 15) << 8) | ((z & 15) << 4) | (x & 15);
        let shift = 4 * (idx & 1);
        let mask = !(0x0f_u8 << shift);
        self.bytes[idx >> 1] = (self.bytes[idx >> 1] & mask) | ((level & 0x0f) << shift);
    }

    #[inline]
    pub fn fill(&mut self, level: u8) {
        let nibble = level & 0x0f;
        self.bytes.fill(nibble | (nibble << 4));
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bytes == [0; LIGHT_LAYER_BYTES]
    }

    /// Repeats the bottom horizontal slice (`y = 0`, first 128 bytes) across all 16 `y` slices
    /// (MC 26.3 `SkyLightSectionStorage.repeatFirstLayer`).
    pub fn repeat_first_layer(&self) -> Self {
        let mut out = [0_u8; LIGHT_LAYER_BYTES];
        for ly in 0..16_usize {
            let dst = ly * 128;
            out[dst..dst + 128].copy_from_slice(&self.bytes[0..128]);
        }
        Self { bytes: out }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionType {
    Empty,
    LightOnly,
    LightAndData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecreaseQueueEntry {
    pub pos: BlockPos,
    pub old_level: u8,
    pub dir_mask: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncreaseQueueEntry {
    pub pos: BlockPos,
    pub target_level: u8,
    pub dir_mask: u8,
    pub from_empty_shape: bool,
    pub from_emission: bool,
}

impl IncreaseQueueEntry {
    // A stored level still needs shape checks when it crosses a face.
    fn stored(pos: BlockPos, target_level: u8, dir_mask: u8) -> Self {
        Self {
            pos,
            target_level,
            dir_mask,
            from_empty_shape: false,
            from_emission: false,
        }
    }
}

type SectionKey = (i32, i32, i32);

#[inline]
fn section_key_for_block(pos: BlockPos) -> SectionKey {
    (pos.x >> 4, pos.y >> 4, pos.z >> 4)
}

/// Keep the most recently inserted 32×32 columns directly addressable. Every
/// slot checks all three signed coordinates. Distant views and taller worlds
/// spill to the usual map, sharing the same one allocation per active layer.
#[derive(Debug, Clone, Default)]
struct LightLayers {
    slots: Vec<Option<(SectionKey, Box<DataLayer>)>>,
    overflow: HashMap<SectionKey, Box<DataLayer>>,
}

impl LightLayers {
    #[inline]
    fn slot((x, y, z): SectionKey) -> usize {
        ((x as usize & 31) << 10) | ((z as usize & 31) << 5) | (y as usize & 31)
    }

    #[inline]
    fn get(&self, key: &SectionKey) -> Option<&DataLayer> {
        if let Some(Some((stored, layer))) = self.slots.get(Self::slot(*key))
            && stored == key
        {
            return Some(layer);
        }
        self.overflow.get(key).map(Box::as_ref)
    }

    #[inline]
    fn get_mut(&mut self, key: &SectionKey) -> Option<&mut DataLayer> {
        if let Some(Some((stored, layer))) = self.slots.get_mut(Self::slot(*key))
            && stored == key
        {
            return Some(layer);
        }
        self.overflow.get_mut(key).map(Box::as_mut)
    }

    fn contains_key(&self, key: &SectionKey) -> bool {
        self.get(key).is_some()
    }

    fn insert(&mut self, key: SectionKey, layer: Box<DataLayer>) {
        if self.slots.is_empty() {
            self.slots.resize_with(32 * 32 * 32, || None);
        }
        if let Some((old, displaced)) = self.slots[Self::slot(key)].replace((key, layer))
            && old != key
        {
            self.overflow.insert(old, displaced);
        }
        self.overflow.remove(&key);
    }

    fn remove(&mut self, key: &SectionKey) {
        if let Some(slot) = self.slots.get_mut(Self::slot(*key))
            && matches!(slot, Some((stored, _)) if stored == key)
        {
            *slot = None;
            return;
        }
        self.overflow.remove(key);
    }
}

/// Network invalidation is column-wide. Adjacent writes usually touch the
/// same few columns, even when a propagation wave crosses several Y sections.
#[derive(Debug, Clone, Default)]
struct AffectedColumns {
    recent: [Option<ChunkPos>; 16],
    columns: HashSet<ChunkPos>,
}

impl AffectedColumns {
    #[inline]
    fn mark(&mut self, x: i32, z: i32) {
        let pos = ChunkPos { x, z };
        let slot = &mut self.recent[(((x & 3) << 2) | (z & 3)) as usize];
        if *slot != Some(pos) {
            *slot = Some(pos);
            self.columns.insert(pos);
        }
    }

    fn clear(&mut self) {
        self.columns.clear();
        self.recent.fill(None);
    }
}

#[derive(Debug, Clone)]
struct LayerStorage {
    is_sky: bool,
    min_light_section_y: i32,
    max_light_section_y_excl: i32,
    section_states: HashMap<SectionKey, u8>,
    // Table growth must move only pointers. Inline 2 KiB layers made a
    // single insert copy tens of MiB when a large view crossed a threshold.
    layers: LightLayers,
    columns_with_sources: HashSet<ChunkPos>,
    to_add: Vec<SectionKey>,
    to_remove: HashSet<SectionKey>,
    affected_columns: AffectedColumns,
    top_sections: HashMap<ChunkPos, i32>,
    current_lowest_y: i32,
}

impl LayerStorage {
    fn new(is_sky: bool, min_light_section_y: i32, max_light_section_y_excl: i32) -> Self {
        Self {
            is_sky,
            min_light_section_y,
            max_light_section_y_excl,
            section_states: HashMap::new(),
            layers: LightLayers::default(),
            columns_with_sources: HashSet::new(),
            to_add: Vec::new(),
            to_remove: HashSet::new(),
            affected_columns: AffectedColumns::default(),
            top_sections: HashMap::new(),
            current_lowest_y: i32::MAX,
        }
    }

    #[inline]
    fn storing_light_for_section(&self, sec: SectionKey) -> bool {
        sec.1 >= self.min_light_section_y
            && sec.1 < self.max_light_section_y_excl
            && self.layers.contains_key(&sec)
    }

    #[inline]
    fn light_on_in_column(&self, chunk: ChunkPos) -> bool {
        self.columns_with_sources.contains(&chunk)
    }

    // Neighboring chunks retain light-only sections even if this column
    // has never been installed or has been evicted. Those values describe
    // different terrain. Keep the shared layer allocations and section
    // counts, but start a new column with no inherited light.
    fn clear_column_light(&mut self, chunk: ChunkPos) {
        for sy in self.min_light_section_y..self.max_light_section_y_excl {
            if let Some(layer) = self.layers.get_mut(&(chunk.x, sy, chunk.z)) {
                layer.fill(0);
            }
        }
    }

    #[inline]
    fn light_on_in_section(&self, sec: SectionKey) -> bool {
        self.light_on_in_column(ChunkPos { x: sec.0, z: sec.2 })
    }

    fn set_light_enabled(&mut self, chunk: ChunkPos, enable: bool) {
        if enable {
            self.columns_with_sources.insert(chunk);
        } else {
            self.columns_with_sources.remove(&chunk);
        }
    }

    fn section_type(&self, sec: SectionKey) -> SectionType {
        let state = self.section_states.get(&sec).copied().unwrap_or(0);
        if state == 0 {
            SectionType::Empty
        } else if (state & SECTION_HAS_DATA_BIT) != 0 {
            SectionType::LightAndData
        } else {
            SectionType::LightOnly
        }
    }

    // New columns only add data. Collapse the overlapping 3x3x3
    // neighborhoods to one lookup per affected section. Bit i represents
    // input row i and affected row i-1, leaving room for both halo rows.
    fn initialize_column(
        &mut self,
        chunk: ChunkPos,
        first: i32,
        sections: &[ChunkSectionView<'_>],
    ) {
        let empty = |v| matches!(v, ChunkSectionView::SingleValue(s) if s.0 == 0);
        if sections.len() > 30
            || first <= self.min_light_section_y
            || first + sections.len() as i32 >= self.max_light_section_y_excl
            || (0..sections.len()).any(|i| {
                self.section_type((chunk.x, first + i as i32, chunk.z)) == SectionType::LightAndData
            })
        {
            for (i, &view) in sections.iter().enumerate() {
                self.update_section_status((chunk.x, first + i as i32, chunk.z), empty(view));
            }
            return;
        }
        let mut data = 0_u32;
        for (i, &view) in sections.iter().enumerate() {
            data |= u32::from(!empty(view)) << i;
        }
        let mut affected = data | (data << 1) | (data << 2);
        while affected != 0 {
            let i = affected.trailing_zeros();
            affected &= affected - 1;
            let y = first - 1 + i as i32;
            // Row i gets contributions from input bits i, i-1 and i-2.
            let count = (((data << 2) >> i) & 7).count_ones() as u8;
            let present = (data << 1) & (1 << i) != 0;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let own = present && dx == 0 && dz == 0;
                    let key = (chunk.x + dx, y, chunk.z + dz);
                    let entry = self.section_states.entry(key).or_default();
                    if *entry == 0 {
                        self.to_remove.remove(&key);
                        self.to_add.push(key);
                    }
                    let neighbors = (*entry & SECTION_NEIGHBOR_MASK) + count - u8::from(own);
                    *entry = (*entry & !SECTION_NEIGHBOR_MASK) | neighbors.min(26);
                    if own {
                        *entry |= SECTION_HAS_DATA_BIT;
                    }
                }
            }
        }
    }

    fn update_section_status(&mut self, sec: SectionKey, section_empty: bool) {
        let old_state = self.section_states.get(&sec).copied().unwrap_or(0);
        let new_state = if section_empty {
            old_state & !SECTION_HAS_DATA_BIT
        } else {
            old_state | SECTION_HAS_DATA_BIT
        };
        if old_state == new_state {
            return;
        }
        self.put_section_state(sec, new_state);
        let delta: i32 = if section_empty { -1 } else { 1 };
        for ox in -1_i32..=1 {
            for oy in -1_i32..=1 {
                for oz in -1_i32..=1 {
                    if ox == 0 && oy == 0 && oz == 0 {
                        continue;
                    }
                    let n_sec = (sec.0 + ox, sec.1 + oy, sec.2 + oz);
                    if n_sec.1 < self.min_light_section_y
                        || n_sec.1 >= self.max_light_section_y_excl
                    {
                        continue;
                    }
                    let n_state = self.section_states.get(&n_sec).copied().unwrap_or(0);
                    let old_count = i32::from(n_state & SECTION_NEIGHBOR_MASK);
                    let new_count = (old_count + delta).clamp(0, 26) as u8;
                    let updated = (n_state & !SECTION_NEIGHBOR_MASK) | new_count;
                    self.put_section_state(n_sec, updated);
                }
            }
        }
    }

    fn put_section_state(&mut self, sec: SectionKey, state: u8) {
        if state != 0 {
            let prev = self.section_states.insert(sec, state).unwrap_or(0);
            if prev == 0 {
                self.to_remove.remove(&sec);
                self.to_add.push(sec);
            }
        } else if self.section_states.remove(&sec).is_some() {
            self.to_remove.insert(sec);
        }
    }

    /// Materializes newly-added sections (`EMPTY -> LIGHT_ONLY / LIGHT_AND_DATA`) before `check_node`.
    /// For Sky, sorts `to_add` top-down so `repeat_first_layer` can inherit cleanly.
    fn materialize_added_sections(&mut self) {
        if self.to_add.is_empty() {
            return;
        }
        let mut added = core::mem::take(&mut self.to_add);
        if self.is_sky {
            added.sort_by_key(|a| std::cmp::Reverse(a.1));
        }
        for sec in added {
            if !self.section_states.contains_key(&sec) || self.layers.contains_key(&sec) {
                continue;
            }
            let layer = self.create_data_layer(sec);
            self.layers.insert(sec, Box::new(layer));
            if self.is_sky {
                self.on_sky_node_added(sec);
            }
            self.mark_section_and_neighbors_affected(sec);
        }
    }

    fn flush_removed_sections(&mut self) {
        if self.to_remove.is_empty() {
            return;
        }
        let removed: Vec<SectionKey> = self.to_remove.drain().collect();
        for sec in &removed {
            self.layers.remove(sec);
        }
        for sec in removed {
            if self.is_sky {
                self.on_sky_node_removed(sec);
            }
            self.affected_columns.mark(sec.0, sec.2);
        }
    }

    fn create_data_layer(&self, sec: SectionKey) -> DataLayer {
        if !self.is_sky {
            return DataLayer::empty();
        }
        let col = ChunkPos { x: sec.0, z: sec.2 };
        let top_sec = self
            .top_sections
            .get(&col)
            .copied()
            .unwrap_or(self.current_lowest_y);
        if top_sec != self.current_lowest_y && sec.1 < top_sec {
            let mut sy = sec.1 + 1;
            while sy < self.max_light_section_y_excl {
                if let Some(above) = self.layers.get(&(sec.0, sy, sec.2)) {
                    return above.repeat_first_layer();
                }
                sy += 1;
            }
        }
        if self.light_on_in_section(sec) {
            DataLayer::filled(MAX_LIGHT_LEVEL)
        } else {
            DataLayer::empty()
        }
    }

    fn on_sky_node_added(&mut self, sec: SectionKey) {
        if self.current_lowest_y > sec.1 {
            self.current_lowest_y = sec.1;
        }
        let col = ChunkPos { x: sec.0, z: sec.2 };
        let old_top = self
            .top_sections
            .get(&col)
            .copied()
            .unwrap_or(self.current_lowest_y);
        if old_top < sec.1 + 1 {
            self.top_sections.insert(col, sec.1 + 1);
        }
    }

    fn on_sky_node_removed(&mut self, sec: SectionKey) {
        let col = ChunkPos { x: sec.0, z: sec.2 };
        let old_top = self
            .top_sections
            .get(&col)
            .copied()
            .unwrap_or(self.current_lowest_y);
        if old_top == sec.1 + 1 {
            let mut sy = sec.1;
            while sy >= self.current_lowest_y && !self.layers.contains_key(&(sec.0, sy, sec.2)) {
                sy -= 1;
            }
            if self.layers.contains_key(&(sec.0, sy, sec.2)) {
                self.top_sections.insert(col, sy + 1);
            } else {
                self.top_sections.remove(&col);
            }
        }
    }

    #[inline]
    fn get_stored_level(&self, pos: BlockPos) -> u8 {
        self.stored_level(pos).unwrap_or(0)
    }

    #[inline]
    fn stored_level(&self, pos: BlockPos) -> Option<u8> {
        let sec = section_key_for_block(pos);
        if sec.1 < self.min_light_section_y || sec.1 >= self.max_light_section_y_excl {
            return None;
        }
        let layer = self.layers.get(&sec)?;
        Some(layer.get(
            (pos.x & 15) as usize,
            (pos.y & 15) as usize,
            (pos.z & 15) as usize,
        ))
    }

    // The six interior neighbors occupy distinct cells and a propagation
    // step can only enqueue later changes to them. A single layer lookup
    // suffices. Section edges still need the live cross-layer path.
    #[inline]
    fn neighborhood(&self, pos: BlockPos) -> (u8, Option<[u8; 6]>) {
        let sec = section_key_for_block(pos);
        if sec.1 < self.min_light_section_y || sec.1 >= self.max_light_section_y_excl {
            return (0, None);
        }
        let Some(layer) = self.layers.get(&sec) else {
            return (0, None);
        };
        let x = (pos.x & 15) as usize;
        let y = (pos.y & 15) as usize;
        let z = (pos.z & 15) as usize;
        let source = layer.get(x, y, z);
        if [x, y, z].into_iter().any(|n| n == 0 || n == 15) {
            return (source, None);
        }
        let levels = [
            layer.get(x, y - 1, z),
            layer.get(x, y + 1, z),
            layer.get(x, y, z - 1),
            layer.get(x, y, z + 1),
            layer.get(x - 1, y, z),
            layer.get(x + 1, y, z),
        ];
        (source, Some(levels))
    }

    #[inline]
    fn set_stored_level(&mut self, pos: BlockPos, level: u8) {
        let sec = section_key_for_block(pos);
        if let Some(layer) = self.layers.get_mut(&sec) {
            layer.set(
                (pos.x & 15) as usize,
                (pos.y & 15) as usize,
                (pos.z & 15) as usize,
                level,
            );
            self.mark_around_and_at_block_pos(pos);
        }
    }

    fn mark_around_and_at_block_pos(&mut self, pos: BlockPos) {
        let min_sx = (pos.x - 1) >> 4;
        let max_sx = (pos.x + 1) >> 4;
        let min_sz = (pos.z - 1) >> 4;
        let max_sz = (pos.z + 1) >> 4;
        for sx in min_sx..=max_sx {
            for sz in min_sz..=max_sz {
                self.affected_columns.mark(sx, sz);
            }
        }
    }

    fn mark_section_and_neighbors_affected(&mut self, sec: SectionKey) {
        for ox in -1_i32..=1 {
            for oz in -1_i32..=1 {
                self.affected_columns.mark(sec.0 + ox, sec.2 + oz);
            }
        }
    }

    fn get_light_value(&self, pos: BlockPos) -> u8 {
        let sec = section_key_for_block(pos);
        if !self.is_sky {
            return self.layers.get(&sec).map_or(0, |layer| {
                layer.get(
                    (pos.x & 15) as usize,
                    (pos.y & 15) as usize,
                    (pos.z & 15) as usize,
                )
            });
        }
        let col = ChunkPos { x: sec.0, z: sec.2 };
        let top_sec = self
            .top_sections
            .get(&col)
            .copied()
            .unwrap_or(self.current_lowest_y);
        if top_sec != self.current_lowest_y && sec.1 < top_sec {
            let mut sy = sec.1;
            let mut ly = (pos.y & 15) as usize;
            while sy < top_sec {
                if let Some(layer) = self.layers.get(&(sec.0, sy, sec.2)) {
                    return layer.get((pos.x & 15) as usize, ly, (pos.z & 15) as usize);
                }
                sy += 1;
                ly = 0;
            }
            MAX_LIGHT_LEVEL
        } else if self.light_on_in_column(col) {
            MAX_LIGHT_LEVEL
        } else {
            0
        }
    }

    #[inline]
    fn sky_top_section(&self, chunk: ChunkPos) -> i32 {
        self.top_sections
            .get(&chunk)
            .copied()
            .unwrap_or(self.current_lowest_y)
    }

    #[inline]
    fn sky_bottom_section(&self) -> i32 {
        self.current_lowest_y
    }

    #[inline]
    fn sky_has_light_data_at_or_below(&self, section_y: i32) -> bool {
        section_y >= self.current_lowest_y
    }

    #[inline]
    fn sky_is_above_data(&self, sec: SectionKey) -> bool {
        let top = self.sky_top_section(ChunkPos { x: sec.0, z: sec.2 });
        top == self.current_lowest_y || sec.1 >= top
    }

    fn export_chunk_layers(
        &self,
        chunk: ChunkPos,
        section_count: usize,
        has_sky_light: bool,
    ) -> (u32, u32, Vec<[u8; LIGHT_LAYER_BYTES]>) {
        if self.is_sky && !has_sky_light {
            return (0, 0, Vec::new());
        }
        let layer_count = section_count + 2;
        let mut present_mask = 0_u32;
        let mut empty_mask = 0_u32;
        let mut arrays = Vec::with_capacity(if self.is_sky { layer_count } else { 4 });
        let top_sec = self.sky_top_section(chunk);
        let col_enabled = self.light_on_in_column(chunk);

        for layer_idx in 0..layer_count {
            let sy = self.min_light_section_y + layer_idx as i32;
            let bit = 1_u32 << layer_idx;
            if !self.is_sky {
                if let Some(dl) = self.layers.get(&(chunk.x, sy, chunk.z))
                    && !dl.is_empty()
                {
                    present_mask |= bit;
                    arrays.push(*dl.as_bytes());
                    continue;
                }
                empty_mask |= bit;
                continue;
            }

            if layer_idx + 1 == layer_count {
                present_mask |= bit;
                arrays.push([0xff; LIGHT_LAYER_BYTES]);
                continue;
            }

            if top_sec != self.current_lowest_y && sy < top_sec {
                if let Some(dl) = self.layers.get(&(chunk.x, sy, chunk.z)) {
                    if !dl.is_empty() {
                        present_mask |= bit;
                        arrays.push(*dl.as_bytes());
                    } else {
                        empty_mask |= bit;
                    }
                } else {
                    let mut search_sy = sy + 1;
                    let mut resolved: Option<DataLayer> = None;
                    while search_sy < top_sec {
                        if let Some(above) = self.layers.get(&(chunk.x, search_sy, chunk.z)) {
                            resolved = Some(above.repeat_first_layer());
                            break;
                        }
                        search_sy += 1;
                    }
                    match resolved {
                        Some(dl) if !dl.is_empty() => {
                            present_mask |= bit;
                            arrays.push(*dl.as_bytes());
                        }
                        Some(_) => {
                            empty_mask |= bit;
                        }
                        None => {
                            if col_enabled {
                                present_mask |= bit;
                                arrays.push([0xff; LIGHT_LAYER_BYTES]);
                            } else {
                                empty_mask |= bit;
                            }
                        }
                    }
                }
            } else if col_enabled {
                present_mask |= bit;
                arrays.push([0xff; LIGHT_LAYER_BYTES]);
            } else {
                empty_mask |= bit;
            }
        }

        (present_mask, empty_mask, arrays)
    }
}

#[derive(Debug, Clone)]
struct LightChannelState {
    storage: LayerStorage,
    block_nodes_to_check: HashSet<BlockPos>,
    decrease_queue: VecDeque<DecreaseQueueEntry>,
    increase_queue: VecDeque<IncreaseQueueEntry>,
}

impl LightChannelState {
    fn new(is_sky: bool, min_light_section_y: i32, max_light_section_y_excl: i32) -> Self {
        Self {
            storage: LayerStorage::new(is_sky, min_light_section_y, max_light_section_y_excl),
            block_nodes_to_check: HashSet::new(),
            decrease_queue: VecDeque::new(),
            increase_queue: VecDeque::new(),
        }
    }

    #[inline]
    fn enqueue_decrease(&mut self, pos: BlockPos, old_level: u8, dir_mask: u8) {
        self.decrease_queue.push_back(DecreaseQueueEntry {
            pos,
            old_level,
            dir_mask,
        });
    }

    fn propagate_increases<const SKY: bool>(
        &mut self,
        blocks: &mut PropagationBlocks<'_>,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
        budget: &mut PropagationBudget,
    ) {
        while let Some(entry) = budget.pop(&mut self.increase_queue) {
            let (mut from_level, nearby) = self.storage.neighborhood(entry.pos);
            if !SKY && entry.from_emission && from_level < entry.target_level {
                self.storage.set_stored_level(entry.pos, entry.target_level);
                from_level = entry.target_level;
            }
            if from_level != entry.target_level || from_level <= 1 {
                continue;
            }
            let empty_below = if SKY && nearby.is_none() {
                count_empty_sections_below_if_at_border(&self.storage, entry.pos)
            } else {
                0
            };
            let mut from_props_cache: Option<BlockLightShapeProps> = None;

            // Border and skylight source entries often have only one face.
            // Visit set bits in the same order as LightDirection::ALL.
            let mut faces = entry.dir_mask & ALL_DIRECTIONS_MASK;
            while faces != 0 {
                let dir = LightDirection::ALL[faces.trailing_zeros() as usize];
                faces &= faces - 1;
                let (dx, dy, dz) = dir.delta();
                let to_pos = BlockPos {
                    x: entry.pos.x + dx,
                    y: entry.pos.y + dy,
                    z: entry.pos.z + dz,
                };
                let to_level = match &nearby {
                    Some(levels) => levels[dir as usize],
                    None => match self.storage.stored_level(to_pos) {
                        Some(level) => level,
                        None => continue,
                    },
                };
                if from_level - 1 <= to_level {
                    continue;
                }
                let to_props = blocks.props(to_pos, props_fn);
                let new_to_level = from_level.saturating_sub(to_props.opacity.max(1));
                if new_to_level <= to_level {
                    continue;
                }
                let from_props = *from_props_cache.get_or_insert_with(|| {
                    if entry.from_empty_shape {
                        BlockLightShapeProps::TRANSPARENT
                    } else {
                        blocks.props(entry.pos, props_fn)
                    }
                });
                if !from_props.shape_occludes(to_props, dir) {
                    self.storage.set_stored_level(to_pos, new_to_level);
                    if new_to_level > 1 {
                        self.enqueue_increase(
                            to_pos,
                            new_to_level,
                            dir.opposite().skip_mask(),
                            !to_props.use_shape_occlusion,
                            false,
                        );
                    }
                    if empty_below > 0 {
                        propagate_from_empty_sections(
                            self,
                            to_pos,
                            dir,
                            new_to_level,
                            true,
                            empty_below,
                        );
                    }
                }
            }
        }
    }

    #[inline]
    fn enqueue_increase(
        &mut self,
        pos: BlockPos,
        target_level: u8,
        dir_mask: u8,
        from_empty_shape: bool,
        from_emission: bool,
    ) {
        self.increase_queue.push_back(IncreaseQueueEntry {
            pos,
            target_level,
            dir_mask,
            from_empty_shape,
            from_emission,
        });
    }
}

/// Stateful incremental cross-chunk sky + block light engine matching MC 26.3
/// `LevelLightEngine` / `BlockLightEngine` / `SkyLightEngine` / `LayerLightSectionStorage`.
#[derive(Debug, Clone)]
pub struct ChunkLightEngine {
    geometry: DimensionGeometry,
    has_sky_light: bool,
    min_section_y: i32,
    block: LightChannelState,
    sky: Option<LightChannelState>,
    sky_sources: HashMap<ChunkPos, ChunkSkyLightSources>,
    loaded_chunks: HashSet<ChunkPos>,
}

enum PropagationBudget {
    Unlimited,
    Slice {
        left: usize,
        started: std::time::Instant,
    },
}

impl PropagationBudget {
    #[inline]
    fn pop<T>(&mut self, queue: &mut VecDeque<T>) -> Option<T> {
        if let Self::Slice { left, started } = self {
            if *left == 0
                || (*left % 256 == 0 && started.elapsed() >= std::time::Duration::from_millis(1))
            {
                *left = 0;
                return None;
            }
            if !queue.is_empty() {
                *left -= 1;
            }
        }
        queue.pop_front()
    }
}

impl ChunkLightEngine {
    pub fn new(geometry: DimensionGeometry, has_sky_light: bool) -> Self {
        let min_section_y = geometry.min_y.div_euclid(16);
        let min_light_section_y = min_section_y - 1;
        let max_light_section_y_excl = min_section_y + geometry.section_count as i32 + 1;
        Self {
            geometry,
            has_sky_light,
            min_section_y,
            block: LightChannelState::new(false, min_light_section_y, max_light_section_y_excl),
            sky: has_sky_light.then(|| {
                LightChannelState::new(true, min_light_section_y, max_light_section_y_excl)
            }),
            sky_sources: HashMap::new(),
            loaded_chunks: HashSet::new(),
        }
    }

    #[inline]
    pub const fn geometry(&self) -> DimensionGeometry {
        self.geometry
    }

    #[inline]
    pub const fn has_sky_light(&self) -> bool {
        self.has_sky_light
    }

    #[inline]
    pub fn has_chunk(&self, chunk: ChunkPos) -> bool {
        self.loaded_chunks.contains(&chunk)
    }

    #[inline]
    pub fn loaded_chunks(&self) -> &HashSet<ChunkPos> {
        &self.loaded_chunks
    }

    #[inline]
    pub fn sky_sources(&self, chunk: ChunkPos) -> Option<&ChunkSkyLightSources> {
        self.sky_sources.get(&chunk)
    }

    #[inline]
    pub fn block_nodes_to_check_len(&self) -> usize {
        self.block.block_nodes_to_check.len()
            + self
                .sky
                .as_ref()
                .map_or(0, |s| s.block_nodes_to_check.len())
    }

    #[inline]
    pub fn decrease_queue_len(&self) -> usize {
        self.block.decrease_queue.len() + self.sky.as_ref().map_or(0, |s| s.decrease_queue.len())
    }

    #[inline]
    pub fn increase_queue_len(&self) -> usize {
        self.block.increase_queue.len() + self.sky.as_ref().map_or(0, |s| s.increase_queue.len())
    }

    #[inline]
    pub fn block_section_type(&self, chunk: ChunkPos, section_y: i32) -> SectionType {
        self.block
            .storage
            .section_type((chunk.x, section_y, chunk.z))
    }

    #[inline]
    pub fn sky_section_type(&self, chunk: ChunkPos, section_y: i32) -> SectionType {
        self.sky.as_ref().map_or(SectionType::Empty, |s| {
            s.storage.section_type((chunk.x, section_y, chunk.z))
        })
    }

    #[inline]
    pub fn sky_light(&self, pos: BlockPos) -> u8 {
        self.sky
            .as_ref()
            .map_or(0, |s| s.storage.get_light_value(pos))
    }

    #[inline]
    pub fn block_light(&self, pos: BlockPos) -> u8 {
        self.block.storage.get_light_value(pos)
    }

    #[inline]
    pub fn has_light_work(&self) -> bool {
        !self.block.block_nodes_to_check.is_empty()
            || !self.block.decrease_queue.is_empty()
            || !self.block.increase_queue.is_empty()
            || !self.block.storage.to_remove.is_empty()
            || !self.block.storage.to_add.is_empty()
            || self.sky.as_ref().is_some_and(|s| {
                !s.block_nodes_to_check.is_empty()
                    || !s.decrease_queue.is_empty()
                    || !s.increase_queue.is_empty()
                    || !s.storage.to_remove.is_empty()
                    || !s.storage.to_add.is_empty()
            })
    }

    pub fn update_section_status(&mut self, chunk: ChunkPos, section_y: i32, section_empty: bool) {
        let sec = (chunk.x, section_y, chunk.z);
        self.block.storage.update_section_status(sec, section_empty);
        if let Some(sky) = &mut self.sky {
            sky.storage.update_section_status(sec, section_empty);
        }
    }

    pub fn set_light_enabled(&mut self, chunk: ChunkPos, enable: bool) {
        self.block.storage.set_light_enabled(chunk, enable);
        if let Some(sky) = &mut self.sky {
            sky.storage.set_light_enabled(chunk, enable);
            if enable {
                let highest_non_source_y = self
                    .sky_sources
                    .get(&chunk)
                    .map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                        s.get_highest_lowest_source_y()
                    })
                    .saturating_sub(1);
                let lowest_full_sec_y = if highest_non_source_y == i32::MIN {
                    i32::MIN
                } else {
                    (highest_non_source_y >> 4) + 1
                };
                let top_sec = sky.storage.sky_top_section(chunk);
                let bottom_sec = sky.storage.sky_bottom_section().max(lowest_full_sec_y);
                for sy in (bottom_sec..top_sec).rev() {
                    if let Some(layer) = sky.storage.layers.get_mut(&(chunk.x, sy, chunk.z))
                        && layer.is_empty()
                    {
                        layer.fill(MAX_LIGHT_LEVEL);
                    }
                }
            }
        }
    }

    /// Initializes section statuses and `ChunkSkyLightSources` for a newly-loaded chunk.
    pub fn initialize_chunk(
        &mut self,
        store: &ChunkStore,
        chunk: ChunkPos,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) {
        self.initialize_with_sources(store, chunk, props_fn, None);
    }

    fn initialize_with_sources(
        &mut self,
        store: &ChunkStore,
        chunk: ChunkPos,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
        prepared: Option<ChunkSkyLightSources>,
    ) {
        let Some(sections) = store.chunk_section_views(chunk) else {
            return;
        };
        if self.loaded_chunks.insert(chunk) {
            // Clear before allocating lower sections that copy the bottom
            // row from above. Border seeds will reintroduce valid light.
            self.block.storage.clear_column_light(chunk);
            if let Some(sky) = &mut self.sky {
                sky.storage.clear_column_light(chunk);
            }
        }
        self.block
            .storage
            .initialize_column(chunk, self.min_section_y, &sections);
        if let Some(sky) = &mut self.sky {
            sky.storage
                .initialize_column(chunk, self.min_section_y, &sections);
        }
        if self.has_sky_light {
            let sources = prepared.unwrap_or_else(|| {
                let mut sources = ChunkSkyLightSources::new(self.geometry.min_y);
                sources.fill_from_sections(self.geometry.min_y, &sections, props_fn);
                sources
            });
            self.sky_sources.insert(chunk, sources);
        }
        self.block.storage.materialize_added_sections();
        if let Some(sky) = &mut self.sky {
            sky.storage.materialize_added_sections();
        }
    }

    /// Seeds sky + block light sources for `chunk` (and border edges from already-lit cardinal neighbors).
    pub fn propagate_light_sources(
        &mut self,
        store: &ChunkStore,
        chunk: ChunkPos,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) {
        self.block.storage.materialize_added_sections();
        if let Some(sky) = &mut self.sky {
            sky.storage.materialize_added_sections();
        }
        self.set_light_enabled(chunk, true);

        // 1. Block light emissions inside `chunk`.
        if let Some(sections) = store.chunk_section_views(chunk) {
            let min_x = chunk.x << 4;
            let min_z = chunk.z << 4;
            let mut sec_buf = vec![(0_u8, false); SECTION_CELLS];
            for (sec_idx, &view) in sections.iter().enumerate() {
                let sec_min_y = self.geometry.min_y + (sec_idx as i32) * 16;
                // Most underground palettes contain no emitters. Check
                // their few entries before expanding all 4096 cells.
                let dark = match view {
                    ChunkSectionView::SingleValue(s) => props_fn(s).emission == 0,
                    ChunkSectionView::Indirect { palette, .. } => {
                        palette.iter().all(|&s| props_fn(s).emission == 0)
                    }
                    ChunkSectionView::Direct { .. } => false,
                };
                if dark {
                    continue;
                }
                unpack_section_props(&mut sec_buf, view, (0, true), |state| {
                    let p = props_fn(state);
                    (p.emission, !p.use_shape_occlusion)
                });
                for (cell_idx, &(emission, empty)) in sec_buf.iter().enumerate() {
                    if emission > 0 {
                        let lx = (cell_idx & 15) as i32;
                        let lz = ((cell_idx >> 4) & 15) as i32;
                        let ly = (cell_idx >> 8) as i32;
                        let pos = BlockPos {
                            x: min_x + lx,
                            y: sec_min_y + ly,
                            z: min_z + lz,
                        };
                        self.block.enqueue_increase(
                            pos,
                            emission,
                            ALL_DIRECTIONS_MASK,
                            empty,
                            true,
                        );
                    }
                }
            }
        }

        // 2. Sky light sources inside `chunk`.
        if let Some(sky) = &mut self.sky {
            let sources = self.sky_sources.get(&chunk);
            let n_sources = self.sky_sources.get(&ChunkPos {
                x: chunk.x,
                z: chunk.z - 1,
            });
            let s_sources = self.sky_sources.get(&ChunkPos {
                x: chunk.x,
                z: chunk.z + 1,
            });
            let w_sources = self.sky_sources.get(&ChunkPos {
                x: chunk.x - 1,
                z: chunk.z,
            });
            let e_sources = self.sky_sources.get(&ChunkPos {
                x: chunk.x + 1,
                z: chunk.z,
            });
            let ceiling = [sources, n_sources, s_sources, w_sources, e_sources]
                .into_iter()
                .flatten()
                .map(ChunkSkyLightSources::get_highest_lowest_source_y)
                .max()
                .unwrap_or(ChunkSkyLightSources::NEGATIVE_INFINITY);
            let top_sec = sky.storage.sky_top_section(chunk);
            let bottom_sec = sky.storage.sky_bottom_section();
            let sec_min_x = chunk.x << 4;
            let sec_min_z = chunk.z << 4;

            for sy in (bottom_sec..top_sec).rev() {
                let sec_key = (chunk.x, sy, chunk.z);
                // Seeding writes this one layer and only queues propagation.
                // Resolve its address once for the entire 16³ section.
                let Some(layer) = sky.storage.layers.get_mut(&sec_key) else {
                    continue;
                };
                let sec_min_y = sy << 4;
                if sec_min_y > ceiling {
                    // Every column and every neighbor is already a source.
                    layer.fill(MAX_LIGHT_LEVEL);
                    continue;
                }
                let sec_max_y = sec_min_y + 15;
                let mut sources_below = false;

                for lz in 0..16_u8 {
                    for lx in 0..16_u8 {
                        let lowest_y = sources
                            .map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(lx, lz)
                            });
                        if lowest_y > sec_max_y {
                            continue;
                        }
                        let n_low = if lz == 0 {
                            n_sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(lx, 15)
                            })
                        } else {
                            sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(lx, lz - 1)
                            })
                        };
                        let s_low = if lz == 15 {
                            s_sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(lx, 0)
                            })
                        } else {
                            sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(lx, lz + 1)
                            })
                        };
                        let w_low = if lx == 0 {
                            w_sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(15, lz)
                            })
                        } else {
                            sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(lx - 1, lz)
                            })
                        };
                        let e_low = if lx == 15 {
                            e_sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(0, lz)
                            })
                        } else {
                            sources.map_or(ChunkSkyLightSources::NEGATIVE_INFINITY, |s| {
                                s.get_lowest_source_y(lx + 1, lz)
                            })
                        };
                        let neighbor_low = n_low.max(s_low).max(w_low).max(e_low);

                        let y_end = sec_min_y.max(lowest_y);
                        for y in (y_end..=sec_max_y).rev() {
                            layer.set(
                                usize::from(lx),
                                (y & 15) as usize,
                                usize::from(lz),
                                MAX_LIGHT_LEVEL,
                            );
                            if y == lowest_y || y < neighbor_low {
                                let mut mask = 0_u8;
                                if y == lowest_y {
                                    mask |= LightDirection::Down.bit();
                                }
                                if y < n_low {
                                    mask |= LightDirection::North.bit();
                                }
                                if y < s_low {
                                    mask |= LightDirection::South.bit();
                                }
                                if y < w_low {
                                    mask |= LightDirection::West.bit();
                                }
                                if y < e_low {
                                    mask |= LightDirection::East.bit();
                                }
                                if mask != 0 {
                                    let pos = BlockPos {
                                        x: sec_min_x + i32::from(lx),
                                        y,
                                        z: sec_min_z + i32::from(lz),
                                    };
                                    sky.increase_queue.push_back(IncreaseQueueEntry::stored(
                                        pos,
                                        MAX_LIGHT_LEVEL,
                                        mask,
                                    ));
                                }
                            }
                        }

                        if lowest_y < sec_min_y {
                            sources_below = true;
                        }
                    }
                }
                if !sources_below {
                    break;
                }
            }
        }

        // 3. Seed light from already-enabled cardinal neighbor border cells into `chunk`.
        self.seed_neighbor_borders_into(chunk);
    }

    // Settle the straight, unobstructed part of each skylight path before
    // running the queue. Only used for a fresh, isolated stream install.
    // The 14x14 interior cannot jump a section horizontally. Keep the
    // entire perimeter on the normal path for cross-chunk gap handling.
    pub(crate) fn seed_stream_sky(&mut self, store: &ChunkStore, chunk: ChunkPos) {
        let (Some(sky), Some(sources)) = (&mut self.sky, self.sky_sources.get(&chunk)) else {
            return;
        };
        if !sky.decrease_queue.is_empty()
            || !sky.block_nodes_to_check.is_empty()
            || !sky.storage.to_remove.is_empty()
            || !sky.storage.to_add.is_empty()
        {
            return;
        }

        let mut blocks = PropagationBlocks::new(store);
        let mut depths = [0_u8; 256];
        let heights = &sources.lowest_source_y;
        let source = |i: usize| BlockPos {
            x: (chunk.x << 4) + (i & 15) as i32,
            y: heights[i],
            z: (chunk.z << 4) + (i >> 4) as i32,
        };
        for z in 1..15 {
            for x in 1..15 {
                let i = x + 16 * z;
                let pos = source(i);
                if pos.y <= self.geometry.min_y
                    || sky.storage.get_stored_level(pos) != MAX_LIGHT_LEVEL
                    || blocks
                        .props(pos, &vanilla_light_shape_props)
                        .use_shape_occlusion
                {
                    continue;
                }
                // At most fourteen steps. Stop at the first shape, extra
                // attenuation, missing section or existing stronger path.
                for d in 1..MAX_LIGHT_LEVEL {
                    let to = BlockPos {
                        y: pos.y - i32::from(d),
                        ..pos
                    };
                    let props = blocks.props(to, &vanilla_light_shape_props);
                    if props.opacity > 1 || props.use_shape_occlusion {
                        break;
                    }
                    let Some(layer) = sky.storage.layers.get_mut(&section_key_for_block(to)) else {
                        break;
                    };
                    let y = (to.y & 15) as usize;
                    let level = MAX_LIGHT_LEVEL - d;
                    if layer.get(x, y, z) >= level {
                        break;
                    }
                    layer.set(x, y, z, level);
                    depths[i] = d;
                }
            }
        }

        for (i, &depth) in depths.iter().enumerate() {
            if depth == 0 {
                continue;
            }
            sky.storage.affected_columns.mark(chunk.x, chunk.z);
            let pos = source(i);
            // If the adjacent source starts at most one block higher,
            // its path already supplies at least level-1 down to its
            // last lit cell. Only queue faces below that common prefix.
            let through = |other: usize| {
                let delta = pos.y - heights[other];
                if delta < -1 {
                    0
                } else {
                    (delta + i32::from(depths[other])).clamp(0, 14) as u8
                }
            };
            let n = through(i - 16);
            let s = through(i + 16);
            let w = through(i - 1);
            let e = through(i + 1);
            let first = depth.min(n.min(s).min(w).min(e) + 1);
            for d in first..=depth.min(MAX_LIGHT_LEVEL - 2) {
                let mut mask = 0;
                if d == depth {
                    mask |= LightDirection::Down.bit();
                }
                if d > n {
                    mask |= LightDirection::North.bit();
                }
                if d > s {
                    mask |= LightDirection::South.bit();
                }
                if d > w {
                    mask |= LightDirection::West.bit();
                }
                if d > e {
                    mask |= LightDirection::East.bit();
                }
                let at = BlockPos {
                    y: pos.y - i32::from(d),
                    ..pos
                };
                sky.enqueue_increase(at, MAX_LIGHT_LEVEL - d, mask, true, false);
            }
        }
    }

    fn seed_neighbor_borders_into(&mut self, chunk: ChunkPos) {
        let borders = [
            (
                ChunkPos {
                    x: chunk.x,
                    z: chunk.z - 1,
                },
                LightDirection::South,
                false,
                15_i32,
            ),
            (
                ChunkPos {
                    x: chunk.x,
                    z: chunk.z + 1,
                },
                LightDirection::North,
                false,
                0_i32,
            ),
            (
                ChunkPos {
                    x: chunk.x - 1,
                    z: chunk.z,
                },
                LightDirection::East,
                true,
                15_i32,
            ),
            (
                ChunkPos {
                    x: chunk.x + 1,
                    z: chunk.z,
                },
                LightDirection::West,
                true,
                0_i32,
            ),
        ];

        let min_y = self.geometry.min_y - 16;
        let max_y = self.geometry.min_y + i32::from(self.geometry.height) + 16;

        for (n_chunk, dir_into_new, fixed_x, fixed_coord) in borders {
            if !self.loaded_chunks.contains(&n_chunk) {
                continue;
            }
            let n_min_x = n_chunk.x << 4;
            let n_min_z = n_chunk.z << 4;
            let dir_mask = dir_into_new.bit();

            if self.block.storage.light_on_in_column(n_chunk) {
                for sy in self.block.storage.min_light_section_y
                    ..self.block.storage.max_light_section_y_excl
                {
                    let Some(layer) = self.block.storage.layers.get(&(n_chunk.x, sy, n_chunk.z))
                    else {
                        continue;
                    };
                    if layer.is_empty() {
                        continue;
                    }
                    let base_y = sy << 4;
                    for ly in 0..16_i32 {
                        let y = base_y + ly;
                        for offset in 0..16_i32 {
                            let pos = if fixed_x {
                                BlockPos {
                                    x: n_min_x + fixed_coord,
                                    y,
                                    z: n_min_z + offset,
                                }
                            } else {
                                BlockPos {
                                    x: n_min_x + offset,
                                    y,
                                    z: n_min_z + fixed_coord,
                                }
                            };
                            let lvl = layer.get(
                                (pos.x & 15) as usize,
                                ly as usize,
                                (pos.z & 15) as usize,
                            );
                            if lvl > 1 {
                                self.block
                                    .increase_queue
                                    .push_back(IncreaseQueueEntry::stored(pos, lvl, dir_mask));
                            }
                        }
                    }
                }
            }

            if let Some(sky) = &mut self.sky
                && sky.storage.light_on_in_column(n_chunk)
            {
                // Only stored sources can propagate. Above the terrain
                // both sides normally have full sky already. Skip whole
                // missing layers and faces where every step is a no-op.
                // A queued decrease can reopen a face, so preserve all
                // candidates while edits are pending.
                let stable = sky.decrease_queue.is_empty()
                    && sky.block_nodes_to_check.is_empty()
                    && sky.storage.to_add.is_empty()
                    && sky.storage.to_remove.is_empty();
                let (dx, _, dz) = dir_into_new.delta();
                for sy in (min_y >> 4)..(max_y >> 4) {
                    let src = sky.storage.layers.get(&(n_chunk.x, sy, n_chunk.z));
                    let dst = sky.storage.layers.get(&(chunk.x, sy, chunk.z));
                    if stable
                        && (src.is_none_or(DataLayer::is_empty)
                            || dst.is_none_or(|d| d.as_bytes() == &[0xff; LIGHT_LAYER_BYTES]))
                    {
                        continue;
                    }
                    for y in (sy << 4)..((sy + 1) << 4) {
                        for offset in 0..16_i32 {
                            let pos = if fixed_x {
                                BlockPos {
                                    x: n_min_x + fixed_coord,
                                    y,
                                    z: n_min_z + offset,
                                }
                            } else {
                                BlockPos {
                                    x: n_min_x + offset,
                                    y,
                                    z: n_min_z + fixed_coord,
                                }
                            };
                            let lvl = if let (true, Some(src), Some(dst)) = (stable, src, dst) {
                                let local = |n: i32| (n & 15) as usize;
                                let source = src.get(local(pos.x), local(y), local(pos.z));
                                if source <= 1
                                    || dst.get(local(pos.x + dx), local(y), local(pos.z + dz))
                                        >= source - 1
                                {
                                    continue;
                                }
                                source
                            } else {
                                sky.storage.get_light_value(pos)
                            };
                            if lvl > 1 {
                                sky.increase_queue
                                    .push_back(IncreaseQueueEntry::stored(pos, lvl, dir_mask));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Convenience helper: initializes `chunk`, propagates its light sources, and runs light updates.
    /// Returns all loaded chunks whose light sections changed.
    pub fn load_chunk(
        &mut self,
        store: &ChunkStore,
        chunk: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Vec<ChunkPos> {
        self.initialize_chunk(store, chunk, &props_fn);
        self.propagate_light_sources(store, chunk, &props_fn);
        let mut affected = self.run_light_updates(store, props_fn);
        if self.loaded_chunks.contains(&chunk) && !affected.contains(&chunk) {
            affected.push(chunk);
        }
        affected
    }

    pub fn unload_chunk(&mut self, chunk: ChunkPos) {
        self.loaded_chunks.remove(&chunk);
        self.sky_sources.remove(&chunk);
        self.block.storage.set_light_enabled(chunk, false);
        if let Some(sky) = &mut self.sky {
            sky.storage.set_light_enabled(chunk, false);
        }
        let max_section_y = self.min_section_y + self.geometry.section_count as i32;
        for sy in self.min_section_y..max_section_y {
            self.update_section_status(chunk, sy, true);
        }
        self.block.storage.flush_removed_sections();
        self.block.storage.affected_columns.clear();
        if let Some(sky) = &mut self.sky {
            sky.storage.flush_removed_sections();
            sky.storage.affected_columns.clear();
        }
    }

    pub fn retain_chunks(&mut self, keep: impl Fn(ChunkPos) -> bool) {
        let to_unload: Vec<ChunkPos> = self
            .loaded_chunks
            .iter()
            .copied()
            .filter(|&cp| !keep(cp))
            .collect();
        for cp in to_unload {
            self.unload_chunk(cp);
        }
    }

    #[inline]
    pub fn check_block(&mut self, pos: BlockPos) {
        self.block.block_nodes_to_check.insert(pos);
        if let Some(sky) = &mut self.sky {
            sky.block_nodes_to_check.insert(pos);
        }
    }

    /// Updates section status + `ChunkSkyLightSources` after a block edit at `pos` in `store`
    /// and queues `pos` for incremental light evaluation.
    pub fn on_block_changed(
        &mut self,
        store: &ChunkStore,
        pos: BlockPos,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) {
        let chunk = ChunkPos {
            x: pos.x >> 4,
            z: pos.z >> 4,
        };
        if !self.loaded_chunks.contains(&chunk) {
            return;
        }
        let max_y = self.geometry.min_y + i32::from(self.geometry.height);
        if !(self.geometry.min_y..max_y).contains(&pos.y) {
            return;
        }
        let sy = pos.y >> 4;
        let sec_idx = (sy - self.min_section_y) as usize;
        if let Some(sections) = store.chunk_section_views(chunk)
            && let Some(&view) = sections.get(sec_idx)
        {
            let empty = matches!(view, ChunkSectionView::SingleValue(s) if s.0 == 0);
            self.update_section_status(chunk, sy, empty);
        }
        if let Some(sources) = self.sky_sources.get_mut(&chunk) {
            let lx = pos.x.rem_euclid(16) as u8;
            let lz = pos.z.rem_euclid(16) as u8;
            sources.update(store, chunk, lx, pos.y, lz, &props_fn);
        }
        self.check_block(pos);
    }

    /// Executes `check_node -> propagate_decreases -> propagate_increases -> affected_sections`
    /// on both block and sky light channels, returning all loaded chunks with affected sections.
    pub fn run_light_updates(
        &mut self,
        store: &ChunkStore,
        props_fn: impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> Vec<ChunkPos> {
        self.advance_updates(store, &props_fn, &mut PropagationBudget::Unlimited);
        self.take_affected_chunks()
    }

    // A streaming install enqueues a single chunk's initial sources. Drain
    // those queues in slices. Keep dirty sections until BOTH channels settle.
    // No old copy can overwrite an intervening edit: all work uses this
    // engine on the world thread, and edits feed the very same queues.
    pub(crate) fn advance_stream_light(
        &mut self,
        store: &ChunkStore,
        limit: usize,
    ) -> Option<Vec<ChunkPos>> {
        let mut budget = PropagationBudget::Slice {
            left: limit,
            started: std::time::Instant::now(),
        };
        self.advance_updates(store, &vanilla_light_shape_props, &mut budget);
        if self.has_light_work() {
            None
        } else {
            Some(self.take_affected_chunks())
        }
    }

    fn advance_updates(
        &mut self,
        store: &ChunkStore,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
        budget: &mut PropagationBudget,
    ) {
        self.run_block_updates(store, props_fn, budget);
        if self.block.decrease_queue.is_empty() && self.block.increase_queue.is_empty() {
            self.run_sky_updates(store, props_fn, budget);
        }
    }

    fn take_affected_chunks(&mut self) -> Vec<ChunkPos> {
        let mut affected_chunks = Vec::new();
        collect_affected_chunks(
            &mut self.block.storage.affected_columns,
            &self.loaded_chunks,
            &mut affected_chunks,
        );
        if let Some(sky) = &mut self.sky {
            collect_affected_chunks(
                &mut sky.storage.affected_columns,
                &self.loaded_chunks,
                &mut affected_chunks,
            );
        }
        affected_chunks
    }

    fn run_block_updates(
        &mut self,
        store: &ChunkStore,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
        budget: &mut PropagationBudget,
    ) {
        self.block.storage.materialize_added_sections();
        let mut blocks = PropagationBlocks::new(store);
        let nodes: Vec<BlockPos> = self.block.block_nodes_to_check.drain().collect();
        for pos in nodes {
            let sec = section_key_for_block(pos);
            if !self.block.storage.storing_light_for_section(sec) {
                continue;
            }
            let props = blocks.props(pos, props_fn);
            let emission = if props.emission > 0 && self.block.storage.light_on_in_section(sec) {
                props.emission.min(MAX_LIGHT_LEVEL)
            } else {
                0
            };
            let old_level = self.block.storage.get_stored_level(pos);
            if emission < old_level {
                self.block.storage.set_stored_level(pos, 0);
                self.block
                    .enqueue_decrease(pos, old_level, ALL_DIRECTIONS_MASK);
            } else {
                self.block.enqueue_decrease(pos, 1, ALL_DIRECTIONS_MASK);
            }
            if emission > 0 {
                self.block.enqueue_increase(
                    pos,
                    emission,
                    ALL_DIRECTIONS_MASK,
                    !props.use_shape_occlusion,
                    true,
                );
            }
        }

        // Propagate decreases.
        while let Some(entry) = budget.pop(&mut self.block.decrease_queue) {
            let old_from_level = entry.old_level;
            for dir in LightDirection::ALL {
                if (entry.dir_mask & dir.bit()) == 0 {
                    continue;
                }
                let (dx, dy, dz) = dir.delta();
                let to_pos = BlockPos {
                    x: entry.pos.x + dx,
                    y: entry.pos.y + dy,
                    z: entry.pos.z + dz,
                };
                let to_sec = section_key_for_block(to_pos);
                let Some(to_level) = self.block.storage.stored_level(to_pos) else {
                    continue;
                };
                if to_level == 0 {
                    continue;
                }
                if to_level <= old_from_level.saturating_sub(1) {
                    let to_props = blocks.props(to_pos, props_fn);
                    let to_emission = if to_props.emission > 0
                        && self.block.storage.light_on_in_section(to_sec)
                    {
                        to_props.emission.min(MAX_LIGHT_LEVEL)
                    } else {
                        0
                    };
                    self.block.storage.set_stored_level(to_pos, 0);
                    if to_emission < to_level {
                        self.block
                            .enqueue_decrease(to_pos, to_level, dir.opposite().skip_mask());
                    }
                    if to_emission > 0 {
                        self.block.enqueue_increase(
                            to_pos,
                            to_emission,
                            ALL_DIRECTIONS_MASK,
                            !to_props.use_shape_occlusion,
                            true,
                        );
                    }
                } else {
                    self.block.enqueue_increase(
                        to_pos,
                        to_level,
                        dir.opposite().bit(),
                        false,
                        false,
                    );
                }
            }
        }

        // Propagate increases.
        self.block
            .propagate_increases::<false>(&mut blocks, props_fn, budget);
        self.block.storage.flush_removed_sections();
    }

    fn run_sky_updates(
        &mut self,
        store: &ChunkStore,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
        budget: &mut PropagationBudget,
    ) {
        let Some(mut sky) = self.sky.take() else {
            return;
        };
        sky.storage.materialize_added_sections();

        let mut blocks = PropagationBlocks::new(store);
        let nodes: Vec<BlockPos> = sky.block_nodes_to_check.drain().collect();
        for pos in nodes {
            let sec = section_key_for_block(pos);
            let lowest_source_y = if sky.storage.light_on_in_section(sec) {
                get_chunk_lowest_source_y(&self.sky_sources, pos.x, pos.z, i32::MAX)
            } else {
                i32::MAX
            };
            if lowest_source_y != i32::MAX {
                update_sky_sources_in_column(
                    &mut sky,
                    &self.sky_sources,
                    pos.x,
                    pos.z,
                    lowest_source_y,
                );
            }
            if !sky.storage.storing_light_for_section(sec) {
                continue;
            }
            if pos.y >= lowest_source_y {
                sky.enqueue_decrease(pos, MAX_LIGHT_LEVEL, LightDirection::Up.skip_mask());
                sky.enqueue_increase(
                    pos,
                    MAX_LIGHT_LEVEL,
                    LightDirection::Up.skip_mask(),
                    false,
                    false,
                );
            } else {
                let old_level = sky.storage.get_stored_level(pos);
                if old_level > 0 {
                    sky.storage.set_stored_level(pos, 0);
                    sky.enqueue_decrease(pos, old_level, ALL_DIRECTIONS_MASK);
                } else {
                    sky.enqueue_decrease(pos, 1, ALL_DIRECTIONS_MASK);
                }
            }
        }

        // Propagate sky decreases.
        while let Some(entry) = budget.pop(&mut sky.decrease_queue) {
            let empty_below = count_empty_sections_below_if_at_border(&sky.storage, entry.pos);
            let old_from_level = entry.old_level;
            for dir in LightDirection::ALL {
                if (entry.dir_mask & dir.bit()) == 0 {
                    continue;
                }
                let (dx, dy, dz) = dir.delta();
                let to_pos = BlockPos {
                    x: entry.pos.x + dx,
                    y: entry.pos.y + dy,
                    z: entry.pos.z + dz,
                };
                let Some(to_level) = sky.storage.stored_level(to_pos) else {
                    continue;
                };
                if to_level == 0 {
                    continue;
                }
                if to_level <= old_from_level.saturating_sub(1) {
                    sky.storage.set_stored_level(to_pos, 0);
                    sky.enqueue_decrease(to_pos, to_level, dir.opposite().skip_mask());
                    propagate_from_empty_sections(
                        &mut sky,
                        to_pos,
                        dir,
                        to_level,
                        false,
                        empty_below,
                    );
                } else {
                    sky.enqueue_increase(to_pos, to_level, dir.opposite().bit(), false, false);
                }
            }
        }

        // Propagate sky increases.
        sky.propagate_increases::<true>(&mut blocks, props_fn, budget);
        sky.storage.flush_removed_sections();
        self.sky = Some(sky);
    }

    /// Exports the current nibble-packed `ChunkLightData` (`layer 0..section_count+2`) for `chunk`.
    pub fn export_chunk_light(&self, chunk: ChunkPos) -> Option<ChunkLightData> {
        if !self.loaded_chunks.contains(&chunk) {
            return None;
        }
        let section_count = self.geometry.section_count;
        let (sky_y_mask, empty_sky_y_mask, sky_arrays) = match &self.sky {
            Some(sky) => sky
                .storage
                .export_chunk_layers(chunk, section_count, self.has_sky_light),
            None => (0, 0, Vec::new()),
        };
        let (block_y_mask, empty_block_y_mask, block_arrays) = self
            .block
            .storage
            .export_chunk_layers(chunk, section_count, false);
        Some(ChunkLightData::from_raw_layers(
            self.geometry.min_y,
            section_count,
            sky_y_mask,
            block_y_mask,
            empty_sky_y_mask,
            empty_block_y_mask,
            sky_arrays,
            block_arrays,
        ))
    }
}

/// Borrow only for one propagation slice. A subsequent edit or unload
/// therefore cannot leave an old section view in the cache.
struct PropagationBlocks<'a> {
    store: &'a ChunkStore,
    sections: [Option<(SectionKey, Option<ChunkSectionView<'a>>)>; 16],
}

impl<'a> PropagationBlocks<'a> {
    fn new(store: &'a ChunkStore) -> Self {
        Self {
            store,
            sections: [None; 16],
        }
    }

    #[inline]
    fn props(
        &mut self,
        pos: BlockPos,
        props_fn: &impl Fn(BlockState) -> BlockLightShapeProps,
    ) -> BlockLightShapeProps {
        let chunk = ChunkPos {
            x: pos.x >> 4,
            z: pos.z >> 4,
        };
        let Some((idx, ly)) = self.store.geometry().section_coords(pos.y) else {
            return if self.store.is_loaded(chunk) {
                BlockLightShapeProps::TRANSPARENT
            } else {
                BlockLightShapeProps::OPAQUE
            };
        };
        let key = (chunk.x, idx as i32, chunk.z);
        let slot = (((chunk.x & 1) << 3) | ((chunk.z & 1) << 2) | (key.1 & 3)) as usize;
        let view = match self.sections[slot] {
            Some((cached, view)) if cached == key => view,
            _ => {
                let view = self.store.chunk_section(chunk, idx);
                self.sections[slot] = Some((key, view));
                view
            }
        };
        view.and_then(|v| v.get((pos.x & 15) as u8, ly as u8, (pos.z & 15) as u8))
            .map_or(BlockLightShapeProps::OPAQUE, props_fn)
    }
}

fn collect_affected_chunks(
    affected_columns: &mut AffectedColumns,
    loaded_chunks: &HashSet<ChunkPos>,
    out: &mut Vec<ChunkPos>,
) {
    for &cp in &affected_columns.columns {
        if loaded_chunks.contains(&cp) && !out.contains(&cp) {
            out.push(cp);
        }
    }
    affected_columns.clear();
}

#[inline]
fn get_chunk_lowest_source_y(
    sky_sources: &HashMap<ChunkPos, ChunkSkyLightSources>,
    x: i32,
    z: i32,
    default_val: i32,
) -> i32 {
    let cp = ChunkPos {
        x: x >> 4,
        z: z >> 4,
    };
    sky_sources.get(&cp).map_or(default_val, |s| {
        s.get_lowest_source_y(x.rem_euclid(16) as u8, z.rem_euclid(16) as u8)
    })
}

fn update_sky_sources_in_column(
    sky: &mut LightChannelState,
    sky_sources: &HashMap<ChunkPos, ChunkSkyLightSources>,
    x: i32,
    z: i32,
    lowest_source_y: i32,
) {
    let world_bottom_y = sky.storage.sky_bottom_section() << 4;
    remove_sky_sources_below(sky, x, z, lowest_source_y, world_bottom_y);
    add_sky_sources_above(sky, sky_sources, x, z, lowest_source_y, world_bottom_y);
}

fn remove_sky_sources_below(
    sky: &mut LightChannelState,
    x: i32,
    z: i32,
    lowest_source_y: i32,
    world_bottom_y: i32,
) {
    if lowest_source_y <= world_bottom_y {
        return;
    }
    let sx = x >> 4;
    let sz = z >> 4;
    let start_y = lowest_source_y - 1;
    let mut sy = start_y >> 4;
    while sky.storage.sky_has_light_data_at_or_below(sy) {
        if sky.storage.storing_light_for_section((sx, sy, sz)) {
            let sec_bottom_y = sy << 4;
            let sec_top_y = sec_bottom_y + 15;
            for y in (sec_bottom_y..=sec_top_y.min(start_y)).rev() {
                let pos = BlockPos { x, y, z };
                if sky.storage.get_stored_level(pos) != MAX_LIGHT_LEVEL {
                    return;
                }
                sky.storage.set_stored_level(pos, 0);
                let dir_mask = if y == lowest_source_y - 1 {
                    ALL_DIRECTIONS_MASK
                } else {
                    LightDirection::Up.skip_mask()
                };
                sky.enqueue_decrease(pos, MAX_LIGHT_LEVEL, dir_mask);
            }
        }
        sy -= 1;
    }
}

fn add_sky_sources_above(
    sky: &mut LightChannelState,
    sky_sources: &HashMap<ChunkPos, ChunkSkyLightSources>,
    x: i32,
    z: i32,
    lowest_source_y: i32,
    world_bottom_y: i32,
) {
    let sx = x >> 4;
    let sz = z >> 4;
    let neighbor_lowest = get_chunk_lowest_source_y(sky_sources, x - 1, z, i32::MIN)
        .max(get_chunk_lowest_source_y(sky_sources, x + 1, z, i32::MIN))
        .max(get_chunk_lowest_source_y(sky_sources, x, z - 1, i32::MIN))
        .max(get_chunk_lowest_source_y(sky_sources, x, z + 1, i32::MIN));
    let start_y = lowest_source_y.max(world_bottom_y);
    let mut sy = start_y >> 4;
    while !sky.storage.sky_is_above_data((sx, sy, sz)) {
        if sky.storage.storing_light_for_section((sx, sy, sz)) {
            let sec_bottom_y = sy << 4;
            let sec_top_y = sec_bottom_y + 15;
            for y in sec_bottom_y.max(start_y)..=sec_top_y {
                let pos = BlockPos { x, y, z };
                if sky.storage.get_stored_level(pos) == MAX_LIGHT_LEVEL {
                    return;
                }
                sky.storage.set_stored_level(pos, MAX_LIGHT_LEVEL);
                if y < neighbor_lowest || y == lowest_source_y {
                    sky.enqueue_increase(
                        pos,
                        MAX_LIGHT_LEVEL,
                        LightDirection::Up.skip_mask(),
                        false,
                        false,
                    );
                }
            }
        }
        sy += 1;
    }
}

fn count_empty_sections_below_if_at_border(storage: &LayerStorage, pos: BlockPos) -> i32 {
    if (pos.y & 15) != 0 {
        return 0;
    }
    let lx = pos.x & 15;
    let lz = pos.z & 15;
    if lx != 0 && lx != 15 && lz != 0 && lz != 15 {
        return 0;
    }
    let sx = pos.x >> 4;
    let sy = pos.y >> 4;
    let sz = pos.z >> 4;
    let mut empty_below = 0_i32;
    while !storage.storing_light_for_section((sx, sy - empty_below - 1, sz))
        && storage.sky_has_light_data_at_or_below(sy - empty_below - 1)
    {
        empty_below += 1;
    }
    empty_below
}

#[inline]
const fn crossed_section_edge(dir: LightDirection, lx: i32, lz: i32) -> bool {
    match dir {
        LightDirection::North => lz == 15,
        LightDirection::South => lz == 0,
        LightDirection::West => lx == 15,
        LightDirection::East => lx == 0,
        LightDirection::Down | LightDirection::Up => false,
    }
}

fn propagate_from_empty_sections(
    sky: &mut LightChannelState,
    to_pos: BlockPos,
    dir: LightDirection,
    to_level: u8,
    increase: bool,
    empty_sections_below: i32,
) {
    if empty_sections_below == 0 || !crossed_section_edge(dir, to_pos.x & 15, to_pos.z & 15) {
        return;
    }
    let sx = to_pos.x >> 4;
    let sz = to_pos.z >> 4;
    let mut sy = (to_pos.y >> 4) - 1;
    let bottom_sy = sy - empty_sections_below + 1;
    while sy >= bottom_sy {
        if sky.storage.storing_light_for_section((sx, sy, sz)) {
            let sec_min_y = sy << 4;
            for ly in (0..16_i32).rev() {
                let p = BlockPos {
                    x: to_pos.x,
                    y: sec_min_y + ly,
                    z: to_pos.z,
                };
                if increase {
                    sky.storage.set_stored_level(p, to_level);
                    if to_level > 1 {
                        sky.enqueue_increase(p, to_level, dir.opposite().skip_mask(), true, false);
                    }
                } else {
                    sky.storage.set_stored_level(p, 0);
                    sky.enqueue_decrease(p, to_level, dir.opposite().skip_mask());
                }
            }
        }
        sy -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChunkSnapshot, LocalBlockPos};
    use ironleaf_model::{BlockPos, BlockWorld, DimensionGeometry};

    const AIR: BlockState = BlockState(0);
    const STONE: BlockState = BlockState(1);
    const LEAVES: BlockState = BlockState(2);
    const WATER: BlockState = BlockState(3);
    const TORCH: BlockState = BlockState(4);
    const GLOWSTONE: BlockState = BlockState(5);

    #[test]
    fn fresh_light_columns_match_sequential_section_updates() {
        for sky in [false, true] {
            let mut fast = LayerStorage::new(sky, -5, 21);
            let mut slow = fast.clone();
            for (x, z, mask) in [
                (-1, -1, 0_u32),
                (-1, 0, 0xffffff),
                (0, -1, 0x800001),
                (0, 0, 0x5a5aa5),
                (1, 0, 0x7ff),
                (-1, 0, 0),
                (-1, 0, 0x808080),
                (1, 0, 0x555555),
            ] {
                let mut views = [ChunkSectionView::SingleValue(AIR); 24];
                for (i, view) in views.iter_mut().enumerate() {
                    let empty = mask & (1 << i) == 0;
                    if !empty {
                        *view = ChunkSectionView::SingleValue(STONE);
                    }
                    slow.update_section_status((x, i as i32 - 4, z), empty);
                }
                fast.initialize_column(ChunkPos { x, z }, -4, &views);
                assert_eq!(fast.section_states, slow.section_states);
                assert_eq!(fast.to_remove, slow.to_remove);
                for storage in [&mut fast, &mut slow] {
                    storage.materialize_added_sections();
                    storage.flush_removed_sections();
                }
                assert_eq!(fast.top_sections, slow.top_sections);
                assert_eq!(fast.affected_columns.columns, slow.affected_columns.columns);
                for key in slow.section_states.keys() {
                    assert_eq!(fast.layers.get(key), slow.layers.get(key));
                }
            }
        }
    }

    #[test]
    fn interior_light_neighbors_match_all_scalar_directions() {
        let mut storage = LayerStorage::new(true, -5, 21);
        let mut layer = DataLayer::empty();
        for i in 0..4096 {
            layer.set(i, i >> 8, i >> 4, ((i * 7 + i / 11) & 15) as u8);
        }
        storage.layers.insert((-1, -3, 2), Box::new(layer));
        for x in -16..0 {
            for y in -48..-32 {
                for z in 32..48 {
                    let pos = BlockPos { x, y, z };
                    let (level, nearby) = storage.neighborhood(pos);
                    assert_eq!(level, storage.get_stored_level(pos));
                    let interior = [x, y, z].iter().all(|n| (1..15).contains(&(n & 15)));
                    assert_eq!(nearby.is_some(), interior);
                    if let Some(levels) = nearby {
                        for dir in LightDirection::ALL {
                            let (dx, dy, dz) = dir.delta();
                            let to = BlockPos {
                                x: x + dx,
                                y: y + dy,
                                z: z + dz,
                            };
                            assert_eq!(Some(levels[dir as usize]), storage.stored_level(to));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn light_layers_keep_colliding_sections_independent() {
        let mut layers = LightLayers::default();
        let keys = [(-1, -4, -1), (31, -4, -1), (-1, 28, -1), (-1, -4, 31)];
        for (i, &key) in keys.iter().enumerate() {
            layers.insert(key, Box::new(DataLayer::filled(i as u8)));
        }
        for (i, key) in keys.iter().enumerate() {
            assert_eq!(layers.get(key), Some(&DataLayer::filled(i as u8)));
            if let Some(layer) = layers.get_mut(key) {
                layer.set(0, 1, 2, 7 + i as u8);
            }
        }
        layers.remove(&keys[3]);
        layers.remove(&keys[0]);
        layers.insert(keys[1], Box::new(DataLayer::empty()));
        assert!(!layers.contains_key(&keys[3]));
        assert!(!layers.contains_key(&keys[0]));
        assert_eq!(layers.get(&keys[1]), Some(&DataLayer::empty()));
        assert_eq!(layers.get(&keys[2]).map(|d| d.get(0, 1, 2)), Some(9));
        layers.remove(&keys[1]);
        assert!(!layers.contains_key(&keys[1]));
    }

    fn test_props(state: BlockState) -> BlockLightProps {
        match state {
            AIR => BlockLightProps::TRANSPARENT,
            STONE => BlockLightProps::OPAQUE,
            LEAVES | WATER => BlockLightProps {
                opacity: 1,
                emission: 0,
            },
            TORCH => BlockLightProps {
                opacity: 0,
                emission: 14,
            },
            GLOWSTONE => BlockLightProps {
                opacity: 15,
                emission: 15,
            },
            _ => BlockLightProps::OPAQUE,
        }
    }

    #[test]
    fn nibble_packing_matches_datalayer_yzx_even_low_odd_high() {
        let mut cells = [0_u8; LIGHT_CELLS_PER_LAYER];
        cells[0] = 5;
        cells[1] = 11;
        let packed = pack_section_nibbles(&cells);
        assert!(packed.is_some());
        if let Some(arr) = packed {
            assert_eq!(arr[0], 5 | (11 << 4));
        }
    }

    #[test]
    fn open_sky_buried_cave_overhang_and_leaf_water_attenuation() -> Result<(), crate::SnapshotError>
    {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut entries = Vec::new();
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                for y in -64..=60 {
                    if (10..=15).contains(&y) && (4..=11).contains(&x) && (4..=11).contains(&z) {
                        continue;
                    }
                    entries.push((LocalBlockPos { x, y, z }, STONE));
                }
            }
        }
        for x in 4..16_u8 {
            for z in 0..16_u8 {
                entries.push((LocalBlockPos { x, y: 70, z }, STONE));
            }
        }
        entries.push((LocalBlockPos { x: 1, y: 70, z: 1 }, LEAVES));
        entries.push((LocalBlockPos { x: 1, y: 68, z: 1 }, STONE));
        for y in 69..=70 {
            for (sx, sz) in [(0, 1), (2, 1), (1, 0), (1, 2)] {
                entries.push((LocalBlockPos { x: sx, y, z: sz }, STONE));
            }
        }
        entries.push((LocalBlockPos { x: 1, y: 70, z: 5 }, WATER));
        entries.push((LocalBlockPos { x: 1, y: 69, z: 5 }, WATER));
        entries.push((LocalBlockPos { x: 1, y: 68, z: 5 }, WATER));
        entries.push((LocalBlockPos { x: 1, y: 67, z: 5 }, STONE));
        for y in 68..=70 {
            for (sx, sz) in [(0, 5), (2, 5), (1, 4), (1, 6)] {
                entries.push((LocalBlockPos { x: sx, y, z: sz }, STONE));
            }
        }
        entries.sort_by_key(|(p, _)| *p);

        let mut store = ChunkStore::new(AIR, 1, 98_304);
        store.restore_chunk(&ChunkSnapshot {
            position: pos,
            default_state: AIR,
            entries,
        })?;

        let light = ChunkLightData::compute_from_chunk(&store, pos, test_props).ok_or(
            crate::SnapshotError::World(ironleaf_model::WorldError::Unavailable),
        )?;

        assert_eq!(light.block_y_mask(), 0);
        assert_eq!(light.empty_block_y_mask(), ALL_LIGHT_LAYERS_MASK);
        assert!(light.block_arrays().is_empty());
        assert_eq!(
            light.sky_y_mask() | light.empty_sky_y_mask(),
            ALL_LIGHT_LAYERS_MASK
        );
        assert_eq!(light.sky_y_mask() & light.empty_sky_y_mask(), 0);
        assert_eq!(
            light.sky_arrays().len(),
            light.sky_y_mask().count_ones() as usize
        );

        assert_eq!(light.sky_light(0, 80, 0), 15);
        assert_eq!(light.sky_light(3, 65, 8), 15);
        assert_eq!(light.sky_light(0, 60, 0), 0);
        assert_eq!(light.sky_light(7, 12, 7), 0);
        assert_eq!(light.sky_light(4, 65, 8), 14);
        assert_eq!(light.sky_light(5, 65, 8), 13);
        assert_eq!(light.sky_light(15, 65, 8), 3);
        assert_eq!(light.sky_light(1, 71, 1), 15);
        assert_eq!(light.sky_light(1, 70, 1), 14);
        assert_eq!(light.sky_light(1, 69, 1), 13);
        assert_eq!(light.sky_light(1, 70, 5), 14);
        assert_eq!(light.sky_light(1, 69, 5), 13);
        assert_eq!(light.sky_light(1, 68, 5), 12);
        Ok(())
    }

    #[test]
    fn emissive_block_light_and_relight_after_edits() -> Result<(), ironleaf_model::WorldError> {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new(AIR, 1, 98_304);
        store.load_chunk(pos)?;
        for y in 0..=4 {
            for z in 0..16 {
                for x in 0..16 {
                    if y == 0 || y == 4 || x == 0 || x == 15 || z == 0 || z == 15 {
                        store.set_block(BlockPos { x, y, z }, STONE)?;
                    }
                }
            }
        }
        store.set_block(BlockPos { x: 8, y: 1, z: 8 }, TORCH)?;

        let light = relight_chunk(&store, pos, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_ne!(light.block_y_mask(), 0);
        assert_eq!(
            light.block_y_mask() | light.empty_block_y_mask(),
            ALL_LIGHT_LAYERS_MASK
        );
        assert_eq!(
            light.block_arrays().len(),
            light.block_y_mask().count_ones() as usize
        );
        assert_eq!(light.sky_light(8, 1, 8), 0);
        assert_eq!(light.block_light(8, 1, 8), 14);
        assert_eq!(light.block_light(9, 1, 8), 13);
        assert_eq!(light.block_light(10, 1, 8), 12);
        assert_eq!(light.block_light(8, 3, 8), 12);
        assert_eq!(light.block_light(8, 5, 8), 0);
        assert_eq!(light.sky_light(8, 5, 8), 15);

        store.set_block(BlockPos { x: 8, y: 1, z: 8 }, GLOWSTONE)?;
        let glow_light = relight_chunk(&store, pos, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(glow_light.block_light(8, 1, 8), 15);
        assert_eq!(glow_light.block_light(9, 1, 8), 14);
        assert_eq!(glow_light.block_light(10, 1, 8), 13);

        store.set_block(BlockPos { x: 8, y: 1, z: 8 }, AIR)?;
        let cleared = relight_chunk(&store, pos, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(cleared.block_y_mask(), 0);
        assert_eq!(cleared.empty_block_y_mask(), ALL_LIGHT_LAYERS_MASK);
        assert!(cleared.block_arrays().is_empty());
        Ok(())
    }

    #[test]
    fn cross_chunk_block_light_propagates_seamlessly() -> Result<(), ironleaf_model::WorldError> {
        let left = ChunkPos { x: 0, z: 0 };
        let right = ChunkPos { x: 1, z: 0 };
        let mut store = ChunkStore::new(AIR, 4, 98_304);
        store.load_chunk(left)?;
        store.load_chunk(right)?;

        for x in 12..=31 {
            for z in 7..=9 {
                for y in 10..=12 {
                    if y == 10 || y == 12 || x == 12 || x == 31 || z == 7 || z == 9 {
                        store.set_block(BlockPos { x, y, z }, STONE)?;
                    }
                }
            }
        }
        store.set_block(BlockPos { x: 15, y: 11, z: 8 }, TORCH)?;

        let left_light = ChunkLightData::compute_with_neighbors(&store, left, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let right_light = ChunkLightData::compute_with_neighbors(&store, right, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;

        assert_eq!(left_light.block_light(15, 11, 8), 14);
        assert_eq!(right_light.block_light(0, 11, 8), 13);
        assert_eq!(right_light.block_light(1, 11, 8), 12);
        assert_eq!(right_light.block_light(12, 11, 8), 1);
        assert_eq!(right_light.block_light(13, 11, 8), 0);
        assert_eq!(right_light.sky_light(0, 11, 8), 0);
        Ok(())
    }

    #[test]
    fn cross_chunk_sky_light_shadow_and_overhang_propagation()
    -> Result<(), ironleaf_model::WorldError> {
        let open_chunk = ChunkPos { x: 0, z: 0 };
        let roof_chunk = ChunkPos { x: 1, z: 0 };
        let mut store = ChunkStore::new(AIR, 9, 98_304);
        for dz in -1..=1 {
            for dx in 0..=2 {
                store.load_chunk(ChunkPos { x: dx, z: dz })?;
            }
        }

        for x in 0..48 {
            for z in -16..32 {
                store.set_block(BlockPos { x, y: 60, z }, STONE)?;
                if x >= 16 {
                    store.set_block(BlockPos { x, y: 70, z }, STONE)?;
                }
            }
        }

        let open_light = ChunkLightData::compute_with_neighbors(&store, open_chunk, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let roof_light = ChunkLightData::compute_with_neighbors(&store, roof_chunk, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;

        assert_eq!(open_light.sky_light(15, 65, 8), 15);
        assert_eq!(roof_light.sky_light(0, 65, 8), 14);
        assert_eq!(roof_light.sky_light(1, 65, 8), 13);
        assert_eq!(roof_light.sky_light(13, 65, 8), 1);
        assert_eq!(roof_light.sky_light(14, 65, 8), 0);
        assert_eq!(roof_light.sky_light(0, 71, 8), 15);
        Ok(())
    }

    #[test]
    fn sixteen_section_nether_and_end_light_geometry() -> Result<(), ironleaf_model::WorldError> {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new_with_geometry(DimensionGeometry::NETHER, AIR, 2, 65_536);
        store.load_chunk(pos)?;
        for x in 0..16 {
            for z in 0..16 {
                store.set_block(BlockPos { x, y: 0, z }, STONE)?;
                store.set_block(BlockPos { x, y: 127, z }, STONE)?;
            }
        }
        store.set_block(BlockPos { x: 8, y: 64, z: 8 }, GLOWSTONE)?;

        let light = ChunkLightData::compute_with_neighbors(&store, pos, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(light.min_y(), 0);
        assert_eq!(light.section_count(), 16);
        assert_eq!(light.layer_count(), 18);
        assert_eq!(light.all_layers_mask(), (1_u32 << 18) - 1);
        assert_eq!(light.sky_y_mask(), 0);
        assert_eq!(light.empty_sky_y_mask(), 0);
        assert!(light.sky_arrays().is_empty());
        assert_eq!(
            light.block_y_mask() | light.empty_block_y_mask(),
            light.all_layers_mask()
        );
        assert_eq!(light.block_light(8, 64, 8), 15);
        assert_eq!(light.block_light(9, 64, 8), 14);
        assert_eq!(light.sky_light(8, 64, 8), 0);
        assert_eq!(light.sky_light(8, 128, 8), 0);
        assert_eq!(light.sky_light(8, 255, 8), 0);

        let end_light = ChunkLightData::compute_with_neighbors_for_sky(
            &store,
            pos,
            DimensionGeometry::END.has_skylight,
            test_props,
        )
        .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_ne!(end_light.sky_y_mask(), 0);
        assert_eq!(end_light.sky_light(0, 200, 0), 15);
        assert_eq!(end_light.sky_light(0, 64, 0), 0);
        Ok(())
    }

    #[test]
    fn unloaded_neighbor_chunks_do_not_leak_perimeter_sky_light()
    -> Result<(), ironleaf_model::WorldError> {
        let center = ChunkPos { x: 0, z: 0 };
        let loaded_neighbor = ChunkPos { x: 1, z: 0 };
        let mut store = ChunkStore::new(AIR, 4, 98_304);
        store.load_chunk(center)?;
        store.load_chunk(loaded_neighbor)?;

        for x in 0..32 {
            for z in 0..16 {
                store.set_block(BlockPos { x, y: 60, z }, STONE)?;
                store.set_block(BlockPos { x, y: 70, z }, STONE)?;
                if z == 0 || z == 15 {
                    for y in 61..=69 {
                        store.set_block(BlockPos { x, y, z }, STONE)?;
                    }
                }
            }
        }
        for z in 0..16 {
            for y in 61..=69 {
                store.set_block(BlockPos { x: 31, y, z }, STONE)?;
            }
        }

        let center_light = ChunkLightData::compute_with_neighbors(&store, center, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(center_light.sky_light(0, 65, 8), 0);
        assert_eq!(center_light.sky_light(8, 65, 8), 0);
        assert_eq!(center_light.sky_light(15, 65, 8), 0);
        assert_eq!(center_light.sky_light(0, 71, 8), 15);
        Ok(())
    }

    #[test]
    fn directional_face_shape_occlusion_blocks_opposing_slabs_and_stair_backs()
    -> Result<(), ironleaf_model::WorldError> {
        let oak_slab_base = blocks::default_state_by_name("oak_slab")
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let bottom_slab_vs = blocks::with_property(oak_slab_base, "type", "bottom")
            .and_then(|s| blocks::with_property(s, "waterlogged", "false"))
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let top_slab_vs = blocks::with_property(oak_slab_base, "type", "top")
            .and_then(|s| blocks::with_property(s, "waterlogged", "false"))
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let oak_stairs_base = blocks::default_state_by_name("oak_stairs")
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let north_bottom_stairs_vs = blocks::with_property(oak_stairs_base, "facing", "north")
            .and_then(|s| blocks::with_property(s, "half", "bottom"))
            .and_then(|s| blocks::with_property(s, "shape", "straight"))
            .and_then(|s| blocks::with_property(s, "waterlogged", "false"))
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let stone_vs = blocks::default_state_by_name("stone")
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let torch_vs = blocks::default_state_by_name("torch")
            .ok_or(ironleaf_model::WorldError::Unavailable)?;

        let bottom_slab = BlockState(bottom_slab_vs.0);
        let top_slab = BlockState(top_slab_vs.0);
        let north_stairs = BlockState(north_bottom_stairs_vs.0);
        let stone = BlockState(stone_vs.0);
        let torch = BlockState(torch_vs.0);

        // Verify opposing slab joint masks occlude horizontally.
        let bs_props = vanilla_light_shape_props(bottom_slab);
        let ts_props = vanilla_light_shape_props(top_slab);
        assert!(bs_props.use_shape_occlusion);
        assert!(ts_props.use_shape_occlusion);
        assert!(bs_props.shape_occludes(ts_props, LightDirection::East));
        assert!(!bs_props.shape_occludes(bs_props, LightDirection::East));

        let pos = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new(AIR, 1, 98_304);
        store.load_chunk(pos)?;

        // Seal a dark stone room at y=10..=14, x=2..=12, z=2..=12.
        for x in 2..=12 {
            for z in 2..=12 {
                for y in 10..=14 {
                    if y == 10 || y == 14 || x == 2 || x == 12 || z == 2 || z == 12 {
                        store.set_block(BlockPos { x, y, z }, stone)?;
                    }
                }
            }
        }
        // Divider wall at x=7 across z=3..=11, y=11..=13:
        // At y=12, place bottom_slab at x=6, top_slab at x=7 -> opposing slab joint blocks light!
        // At y=11 and y=13, seal with stone so only y=12 could potentially pass.
        for z in 3..=11 {
            store.set_block(BlockPos { x: 7, y: 11, z }, stone)?;
            store.set_block(BlockPos { x: 7, y: 13, z }, stone)?;
            store.set_block(BlockPos { x: 6, y: 11, z }, stone)?;
            store.set_block(BlockPos { x: 6, y: 13, z }, stone)?;
            store.set_block(BlockPos { x: 6, y: 12, z }, bottom_slab)?;
            store.set_block(BlockPos { x: 7, y: 12, z }, top_slab)?;
        }
        store.set_block(BlockPos { x: 4, y: 12, z: 7 }, torch)?;

        let light =
            ChunkLightData::compute_from_chunk_with_shapes(&store, pos, vanilla_light_shape_props)
                .ok_or(ironleaf_model::WorldError::Unavailable)?;

        assert_eq!(light.block_light(4, 12, 7), 14);
        assert!(light.block_light(6, 12, 7) >= 11);
        // Opposing slab joint (bottom_slab at x=6, top_slab at x=7) blocks light into x=7 and x=8!
        assert_eq!(light.block_light(7, 12, 7), 0);
        assert_eq!(light.block_light(8, 12, 7), 0);

        // Now test stairs: north_bottom_stairs at (6, 12, 7) with torch at (6, 12, 8) (south side)
        // vs (6, 12, 6) (north back face).
        for z in 3..=11 {
            store.set_block(BlockPos { x: 6, y: 12, z }, AIR)?;
            store.set_block(BlockPos { x: 7, y: 12, z }, AIR)?;
        }
        store.set_block(BlockPos { x: 4, y: 12, z: 7 }, AIR)?;
        // Seal around z=6 except stairs at (6, 12, 7)
        for x in 3..=11 {
            for y in 11..=13 {
                if x != 6 || y != 12 {
                    store.set_block(BlockPos { x, y, z: 7 }, stone)?;
                }
            }
        }
        store.set_block(BlockPos { x: 6, y: 12, z: 7 }, north_stairs)?;
        store.set_block(BlockPos { x: 6, y: 12, z: 9 }, torch)?;
        let stair_light =
            ChunkLightData::compute_from_chunk_with_shapes(&store, pos, vanilla_light_shape_props)
                .ok_or(ironleaf_model::WorldError::Unavailable)?;
        // Light enters south (open) face of north-facing stairs, but is blocked at north (full) back face!
        assert!(stair_light.block_light(6, 12, 7) > 0);
        assert_eq!(stair_light.block_light(6, 12, 6), 0);
        Ok(())
    }

    #[test]
    fn chunk_sky_light_sources_handles_empty_sections_and_bottom_slabs()
    -> Result<(), ironleaf_model::WorldError> {
        let oak_slab_base = blocks::default_state_by_name("oak_slab")
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        let bottom_slab = BlockState(
            blocks::with_property(oak_slab_base, "type", "bottom")
                .and_then(|s| blocks::with_property(s, "waterlogged", "false"))
                .ok_or(ironleaf_model::WorldError::Unavailable)?
                .0,
        );
        let stone = BlockState(
            blocks::default_state_by_name("stone")
                .ok_or(ironleaf_model::WorldError::Unavailable)?
                .0,
        );

        let pos = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new(AIR, 1, 98_304);
        store.load_chunk(pos)?;
        // Column (2, 2): bottom slab at y=100, empty sections below -> lowest_source_y = 100
        store.set_block(BlockPos { x: 2, y: 100, z: 2 }, bottom_slab)?;
        // Column (3, 3): stone at y=80 -> lowest_source_y = 81
        store.set_block(BlockPos { x: 3, y: 80, z: 3 }, stone)?;

        let mut sources = ChunkSkyLightSources::new(store.geometry().min_y);
        sources.fill_from_chunk(&store, pos, &vanilla_light_shape_props);
        assert_eq!(
            sources.get_lowest_source_y(0, 0),
            ChunkSkyLightSources::NEGATIVE_INFINITY
        );
        assert_eq!(sources.get_lowest_source_y(2, 2), 100);
        assert_eq!(sources.get_lowest_source_y(3, 3), 81);
        assert_eq!(sources.get_highest_lowest_source_y(), 100);

        let light =
            ChunkLightData::compute_from_chunk_with_shapes(&store, pos, vanilla_light_shape_props)
                .ok_or(ironleaf_model::WorldError::Unavailable)?;
        // Bottom slab at y=100 has sky=15 inside it, and blocks straight-down sky to y=99 (only side-diffused 14!).
        assert_eq!(light.sky_light(2, 100, 2), 15);
        assert_eq!(light.sky_light(2, 99, 2), 14);
        Ok(())
    }

    #[test]
    fn padding_layers_diffuse_horizontally_in_layer_0_and_top_layer()
    -> Result<(), ironleaf_model::WorldError> {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new_with_geometry(DimensionGeometry::NETHER, AIR, 1, 65_536);
        store.load_chunk(pos)?;

        // Seal y=0 and y=255 except leave a stone wall surrounding a torch at (8, 0, 8) and (8, 255, 8).
        // Horizontal light inside y=0 and y=255 is blocked by stone walls at x=9,
        // so light at (10, 0, 8) and (10, 255, 8) can ONLY arrive via Layer 0 (y=-1) / Top Layer (y=256)
        // horizontal 3D BFS diffusion!
        for x in 6..=10 {
            for z in 6..=10 {
                store.set_block(BlockPos { x, y: 1, z }, STONE)?;
                store.set_block(BlockPos { x, y: 254, z }, STONE)?;
                if x != 8 || z != 8 {
                    store.set_block(BlockPos { x, y: 0, z }, STONE)?;
                    store.set_block(BlockPos { x, y: 255, z }, STONE)?;
                }
            }
        }
        // Leave air shafts at (10, 0, 8) and (10, 255, 8) to verify re-entry from padding layers!
        store.set_block(BlockPos { x: 10, y: 0, z: 8 }, AIR)?;
        store.set_block(
            BlockPos {
                x: 10,
                y: 255,
                z: 8,
            },
            AIR,
        )?;
        store.set_block(BlockPos { x: 8, y: 0, z: 8 }, TORCH)?;
        store.set_block(BlockPos { x: 8, y: 255, z: 8 }, TORCH)?;

        let light = ChunkLightData::compute_from_chunk_for_sky(&store, pos, false, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;

        // Layer 0 (below min_y=0): (8, 15, 8) = 13, (9, 15, 8) = 12, (10, 15, 8) = 11 -> diffuses back up to (10, 0, 8) = 10!
        assert_eq!(light.block_layer_light(0, 8, 15, 8), 13);
        assert_eq!(light.block_layer_light(0, 9, 15, 8), 12);
        assert_eq!(light.block_layer_light(0, 10, 15, 8), 11);
        assert_eq!(light.block_light(10, 0, 8), 10);

        // Top Layer (above max_y-1=255): (8, 0, 8) = 13, (9, 0, 8) = 12, (10, 0, 8) = 11 -> diffuses back down to (10, 255, 8) = 10!
        let top_layer = light.layer_count() - 1;
        assert_eq!(light.block_layer_light(top_layer, 8, 0, 8), 13);
        assert_eq!(light.block_layer_light(top_layer, 9, 0, 8), 12);
        assert_eq!(light.block_layer_light(top_layer, 10, 0, 8), 11);
        assert_eq!(light.block_light(10, 255, 8), 10);
        Ok(())
    }

    fn illuminate_neighbors(
        store: &mut ChunkStore,
        engine: &mut ChunkLightEngine,
    ) -> Result<Vec<(ChunkPos, BlockPos)>, ironleaf_model::WorldError> {
        let block = |name| {
            ironleaf_model::blocks::default_state_by_name(name)
                .map(|s| BlockState(s.0))
                .ok_or(ironleaf_model::WorldError::Unavailable)
        };
        // Exercise all four face indices and both ends of the local Y range.
        let mut inside = Vec::new();
        for (x, y, z, dx, dz) in [
            (-17, -48, -12, 1, 0),
            (0, -1, -4, -1, 0),
            (-9, 15, -17, 0, 1),
            (-2, 64, 0, 0, -1),
        ] {
            let source = BlockPos { x, y, z };
            let face = crate::chunk_position(source);
            store.load_chunk(face)?;
            store.set_block(source, block("glowstone")?)?;
            engine.load_chunk(store, face, vanilla_light_shape_props);
            inside.push((
                face,
                BlockPos {
                    x: x + dx,
                    y,
                    z: z + dz,
                },
            ));
        }
        Ok(inside)
    }

    #[test]
    fn streamed_sources_cross_all_four_faces_and_shadow_negative_columns()
    -> Result<(), ironleaf_model::WorldError> {
        let center = ChunkPos { x: -1, z: -1 };
        let mut store = ChunkStore::new(AIR, 5, 98_304);
        let mut engine = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
        let inside = illuminate_neighbors(&mut store, &mut engine)?;
        // Stream a new chunk into an already illuminated neighborhood.
        store.load_chunk(center)?;
        let roof = BlockPos {
            x: -8,
            y: 32,
            z: -7,
        };
        let stone = ironleaf_model::blocks::default_state_by_name("stone")
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        store.set_block(roof, BlockState(stone.0))?;
        engine.initialize_chunk(&store, center, &vanilla_light_shape_props);
        engine.propagate_light_sources(&store, center, &vanilla_light_shape_props);
        assert!((0..8192).any(|_| engine.advance_stream_light(&store, 127).is_some()));
        let exported = engine
            .export_chunk_light(center)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        for (_, pos) in inside {
            assert_eq!(engine.block_light(pos), 14, "{pos:?}");
            assert_eq!(
                exported.block_light((pos.x & 15) as u8, pos.y, (pos.z & 15) as u8),
                14
            );
        }
        assert_eq!(exported.sky_light(8, 33, 9), 15);
        assert_eq!(exported.sky_light(8, 32, 9), 0);
        assert_eq!(exported.sky_light(8, 31, 9), 14);
        Ok(())
    }

    #[test]
    fn opaque_blocks_and_neighbor_light_survive_preload_and_eviction()
    -> Result<(), ironleaf_model::WorldError> {
        use ironleaf_model::WorldError;

        #[derive(Debug, Clone, Copy)]
        enum Order {
            Stream,
            Preload,
            Reload,
        }

        fn load(order: Order, height: i32) -> Result<Vec<ChunkLightData>, WorldError> {
            let center = ChunkPos { x: -1, z: -1 };
            let mut store = ChunkStore::new(AIR, 5, 98_304);
            let mut engine = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
            let roof = BlockPos {
                x: -8,
                y: height,
                z: -7,
            };
            let beside_lamp = BlockPos {
                x: -16,
                y: -48,
                z: -12,
            };
            let stone = ironleaf_model::blocks::default_state_by_name("stone")
                .map(|s| BlockState(s.0))
                .ok_or(WorldError::Unavailable)?;
            let insert = |store: &mut ChunkStore| -> Result<(), WorldError> {
                store.load_chunk(center)?;
                store.set_block(roof, stone)?;
                store.set_block(beside_lamp, stone)?;
                Ok(())
            };
            match order {
                Order::Preload => insert(&mut store)?,
                Order::Reload => {
                    store.load_chunk(center)?;
                }
                Order::Stream => {}
            }
            let faces = illuminate_neighbors(&mut store, &mut engine)?;
            if matches!(order, Order::Reload) {
                // Retained light-only sections can still contain full sun
                // and light from the adjacent lamp after eviction.
                engine.load_chunk(&store, center, vanilla_light_shape_props);
                assert_eq!(engine.sky_light(roof), 15);
                assert_eq!(engine.block_light(beside_lamp), 14);
                engine.unload_chunk(center);
                assert!(store.unload_chunk(center));
            }
            if !matches!(order, Order::Preload) {
                insert(&mut store)?;
            }
            engine.initialize_chunk(&store, center, &vanilla_light_shape_props);
            engine.propagate_light_sources(&store, center, &vanilla_light_shape_props);
            assert!((0..8192).any(|_| engine.advance_stream_light(&store, 127).is_some()));
            let all = std::iter::once(center).chain(faces.into_iter().map(|(at, _)| at));
            let exported: Vec<_> = all
                .map(|at| engine.export_chunk_light(at).ok_or(WorldError::Unavailable))
                .collect::<Result<_, _>>()?;
            assert_eq!(exported[0].sky_light(8, height, 9), 0, "{order:?}");
            assert_eq!(exported[0].sky_light(8, height - 1, 9), 14, "{order:?}");
            assert_eq!(exported[0].block_light(0, -48, 4), 0, "{order:?}");
            Ok(exported)
        }
        for y in [32, 48, 64] {
            let fresh = load(Order::Stream, y)?;
            for order in [Order::Preload, Order::Reload] {
                let alternate = load(order, y)?;
                for (i, (a, b)) in fresh.iter().zip(&alternate).enumerate() {
                    assert!(a == b, "{order:?} at Y {y}, light differed in chunk {i}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn streamed_sky_columns_match_queue_across_water_shelves_and_edits()
    -> Result<(), ironleaf_model::WorldError> {
        let mut store = ChunkStore::new(AIR, 4, 98_304);
        let mut full = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
        let mut sliced = full.clone();
        let block = |name| {
            ironleaf_model::blocks::default_state_by_name(name)
                .map(|s| BlockState(s.0))
                .ok_or(ironleaf_model::WorldError::Unavailable)
        };
        let water = block("water")?;
        let slab = block("oak_slab")?;
        let leaves = block("oak_leaves")?;
        let chunks = [
            ChunkPos { x: -1, z: -1 },
            ChunkPos { x: 0, z: -1 },
            ChunkPos { x: -1, z: 0 },
            ChunkPos { x: 0, z: 0 },
        ];
        for (k, &chunk) in chunks.iter().enumerate() {
            store.load_chunk(chunk)?;
            for dz in 0..16 {
                for dx in 0..16 {
                    let x = chunk.x * 16 + dx;
                    let z = chunk.z * 16 + dz;
                    let top = if k == 0 { 63 } else { 60 + (dx * dz) % 7 };
                    let floor = 40 + (dx * 13 + dz * 5) % 21;
                    store.set_block(BlockPos { x, y: floor, z }, STONE)?;
                    if k != 3 || dx < 10 {
                        for y in floor + 1..=top {
                            store.set_block(BlockPos { x, y, z }, water)?;
                        }
                    }
                    if k == 2 && dx % 4 == 0 {
                        let state = if dz % 2 == 0 { slab } else { leaves };
                        store.set_block(BlockPos { x, y: 68, z }, state)?;
                    }
                }
            }
            full.load_chunk(&store, chunk, vanilla_light_shape_props);
            sliced.initialize_chunk(&store, chunk, &vanilla_light_shape_props);
            sliced.propagate_light_sources(&store, chunk, &vanilla_light_shape_props);
            sliced.seed_stream_sky(&store, chunk);
            if k == 0 {
                assert_eq!(
                    sliced.sky_light(BlockPos {
                        x: -8,
                        y: 63,
                        z: -8
                    }),
                    14
                );
            }
            assert!((0..8192).any(|_| sliced.advance_stream_light(&store, 73).is_some()));
            for &visible in &chunks[..=k] {
                assert_eq!(
                    full.export_chunk_light(visible),
                    sliced.export_chunk_light(visible)
                );
            }
        }
        let pos = BlockPos {
            x: -1,
            y: 63,
            z: -1,
        };
        for state in [STONE, AIR, water] {
            store.set_block(pos, state)?;
            for engine in [&mut full, &mut sliced] {
                engine.on_block_changed(&store, pos, vanilla_light_shape_props);
                engine.run_light_updates(&store, vanilla_light_shape_props);
            }
            for chunk in chunks {
                assert_eq!(
                    full.export_chunk_light(chunk),
                    sliced.export_chunk_light(chunk)
                );
            }
        }
        Ok(())
    }

    #[test]
    fn sliced_light_matches_full_updates_with_border_edits()
    -> Result<(), ironleaf_model::WorldError> {
        let left = ChunkPos { x: -1, z: 0 };
        let right = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new(AIR, 4, 98_304);
        for pos in [left, right] {
            store.load_chunk(pos)?;
        }
        let block = |name| {
            ironleaf_model::blocks::default_state_by_name(name)
                .map(|s| BlockState(s.0))
                .ok_or(ironleaf_model::WorldError::Unavailable)
        };
        for x in -8..8 {
            for z in 1..15 {
                store.set_block(BlockPos { x, y: 72, z }, block("stone")?)?;
            }
        }
        let lamp = BlockPos { x: -1, y: 68, z: 8 };
        let neighbor = BlockPos { x: 0, ..lamp };
        let mut full = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
        full.load_chunk(&store, left, vanilla_light_shape_props);
        let mut sliced = full.clone();
        full.load_chunk(&store, right, vanilla_light_shape_props);
        sliced.initialize_chunk(&store, right, &vanilla_light_shape_props);
        sliced.propagate_light_sources(&store, right, &vanilla_light_shape_props);
        assert!(sliced.advance_stream_light(&store, 1).is_none());
        // An edit while another chunk is under construction must win.
        for (pos, state) in [
            (lamp, block("glowstone")?),
            (BlockPos { x: 0, y: 72, z: 8 }, AIR),
            (lamp, AIR),
        ] {
            store.set_block(pos, state)?;
            for engine in [&mut full, &mut sliced] {
                engine.on_block_changed(&store, pos, vanilla_light_shape_props);
            }
            full.run_light_updates(&store, vanilla_light_shape_props);
            let mut passes = 0;
            while sliced.advance_stream_light(&store, 127).is_none() {
                passes += 1;
                assert!(passes < 8192, "lighting did not settle");
            }
            assert!(!sliced.has_light_work());
            for chunk in [left, right] {
                assert_eq!(
                    sliced.export_chunk_light(chunk),
                    full.export_chunk_light(chunk)
                );
            }
            assert_eq!(
                sliced.block_light(neighbor),
                if store.block(lamp)? == AIR { 0 } else { 14 }
            );
        }
        Ok(())
    }

    #[test]
    fn incremental_chunk_light_engine_cross_chunk_decrease_and_increase()
    -> Result<(), ironleaf_model::WorldError> {
        let left = ChunkPos { x: 0, z: 0 };
        let right = ChunkPos { x: 1, z: 0 };
        let mut store = ChunkStore::new(AIR, 4, 98_304);
        store.load_chunk(left)?;
        store.load_chunk(right)?;

        // Stone floor at y=60 and roof at y=70 across both chunks, open side on x=0? No, seal dark cave
        // spanning x=10..=24, y=61..=69, z=6..=10.
        for x in 10..=24 {
            for z in 6..=10 {
                for y in 60..=70 {
                    if y == 60 || y == 70 || x == 10 || x == 24 || z == 6 || z == 10 {
                        store.set_block(BlockPos { x, y, z }, STONE)?;
                    }
                }
            }
        }

        let mut engine = ChunkLightEngine::new(DimensionGeometry::OVERWORLD, true);
        let shape_fn = |st: BlockState| BlockLightShapeProps::from(test_props(st));
        engine.load_chunk(&store, left, shape_fn);
        engine.load_chunk(&store, right, shape_fn);

        assert_eq!(engine.sky_light(BlockPos { x: 16, y: 65, z: 8 }), 0);
        assert_eq!(engine.block_light(BlockPos { x: 16, y: 65, z: 8 }), 0);

        // Place torch at (15, 65, 8) on border -> incremental increase across x=15 -> x=16!
        let torch_pos = BlockPos { x: 15, y: 65, z: 8 };
        store.set_block(torch_pos, TORCH)?;
        engine.on_block_changed(&store, torch_pos, shape_fn);
        let affected_inc = engine.run_light_updates(&store, shape_fn);
        assert!(affected_inc.contains(&left));
        assert!(affected_inc.contains(&right));
        assert_eq!(engine.block_light(BlockPos { x: 15, y: 65, z: 8 }), 14);
        assert_eq!(engine.block_light(BlockPos { x: 16, y: 65, z: 8 }), 13);
        assert_eq!(engine.block_light(BlockPos { x: 20, y: 65, z: 8 }), 9);

        // Place secondary torch at (22, 65, 8) (level 14), then remove (15, 65, 8) ->
        // decrease queue clears (15..=20) where <= old_level, while re-seeding from (22, 65, 8)
        // so (20, 65, 8) stays lit at 12!
        let torch2_pos = BlockPos { x: 22, y: 65, z: 8 };
        store.set_block(torch2_pos, TORCH)?;
        engine.on_block_changed(&store, torch2_pos, shape_fn);
        engine.run_light_updates(&store, shape_fn);
        assert_eq!(engine.block_light(BlockPos { x: 20, y: 65, z: 8 }), 12);

        store.set_block(torch_pos, AIR)?;
        engine.on_block_changed(&store, torch_pos, shape_fn);
        let affected_dec = engine.run_light_updates(&store, shape_fn);
        assert!(affected_dec.contains(&left));
        assert!(affected_dec.contains(&right));
        assert_eq!(engine.block_light(BlockPos { x: 15, y: 65, z: 8 }), 7);
        assert_eq!(engine.block_light(BlockPos { x: 20, y: 65, z: 8 }), 12);

        // Remove second torch -> whole cave returns to dark (0).
        store.set_block(torch2_pos, AIR)?;
        engine.on_block_changed(&store, torch2_pos, shape_fn);
        engine.run_light_updates(&store, shape_fn);
        assert_eq!(engine.block_light(BlockPos { x: 15, y: 65, z: 8 }), 0);
        assert_eq!(engine.block_light(BlockPos { x: 16, y: 65, z: 8 }), 0);
        assert_eq!(engine.block_light(BlockPos { x: 22, y: 65, z: 8 }), 0);

        // Punch skylight hole in roof at (15, 70, 8) -> skylight streams down & crosses into right chunk!
        let roof_hole = BlockPos { x: 15, y: 70, z: 8 };
        store.set_block(roof_hole, AIR)?;
        engine.on_block_changed(&store, roof_hole, shape_fn);
        let affected_sky = engine.run_light_updates(&store, shape_fn);
        assert!(affected_sky.contains(&left));
        assert!(affected_sky.contains(&right));
        assert_eq!(engine.sky_light(BlockPos { x: 15, y: 65, z: 8 }), 15);
        assert_eq!(engine.sky_light(BlockPos { x: 16, y: 65, z: 8 }), 14);

        // Re-plug roof hole -> skylight decreases back to 0 across both chunks!
        store.set_block(roof_hole, STONE)?;
        engine.on_block_changed(&store, roof_hole, shape_fn);
        engine.run_light_updates(&store, shape_fn);
        assert_eq!(engine.sky_light(BlockPos { x: 15, y: 65, z: 8 }), 0);
        assert_eq!(engine.sky_light(BlockPos { x: 16, y: 65, z: 8 }), 0);

        let exported = engine
            .export_chunk_light(right)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(exported.sky_light(0, 65, 8), 0);
        assert_eq!(exported.sky_light(0, 71, 8), 15);
        Ok(())
    }
}
