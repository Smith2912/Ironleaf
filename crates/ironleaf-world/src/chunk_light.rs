//! Nibble-packed 16x16x16 BFS sky + block lighting engine matching Minecraft 26.3
//! `DataLayer` (YZX nibble layout, low nibble even, high nibble odd) across 18-layer
//! (16-section Nether/End) or 26-layer (24-section Overworld) chunk columns, with
//! 3x3 cross-chunk neighborhood propagation for seamless chunk borders.

use std::collections::VecDeque;

use ironleaf_model::{BlockState, ChunkPos, DimensionGeometry};

use crate::{CHUNK_MIN_Y, CHUNK_SECTION_COUNT, ChunkSectionView, ChunkStore, SECTION_CELLS};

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
    fn pack(self) -> u8 {
        (self.opacity.min(MAX_LIGHT_LEVEL) & 0x0f)
            | ((self.emission.min(MAX_LIGHT_LEVEL) & 0x0f) << 4)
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
        Self::compute_from_chunk_for_sky(
            store,
            position,
            default_has_sky_light(geometry.min_y, geometry.section_count),
            props_fn,
        )
    }

    /// Compute full sky and block lighting for one isolated chunk with an explicit
    /// `has_sky_light` flag (`false` for Nether and End so `sky_light` stays `0` everywhere).
    pub fn compute_from_chunk_for_sky(
        store: &ChunkStore,
        position: ChunkPos,
        has_sky_light: bool,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Self> {
        let sections = store.chunk_section_views(position)?;
        Some(Self::compute_from_section_slice_for_sky(
            store.geometry().min_y,
            &sections,
            has_sky_light,
            &props_fn,
        ))
    }

    /// Compute full sky and block lighting across a 3x3 chunk neighborhood in `ChunkStore`
    /// (`48 x height x 48` padded buffer, 16-block halo covers full max light level `15`),
    /// eliminating chunk-edge seams for both sky and block light.
    pub fn compute_with_neighbors(
        store: &ChunkStore,
        center: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Self> {
        let geometry = store.geometry();
        Self::compute_with_neighbors_for_sky(
            store,
            center,
            default_has_sky_light(geometry.min_y, geometry.section_count),
            props_fn,
        )
    }

    /// Compute full sky and block lighting across a 3x3 chunk neighborhood with an explicit
    /// `has_sky_light` flag. Unloaded neighbor chunks are treated as opaque (matching MC 26.3
    /// `LightEngine.getState` returning bedrock) so perimeter `AIR` never leaks light across
    /// missing borders.
    pub fn compute_with_neighbors_for_sky(
        store: &ChunkStore,
        center: ChunkPos,
        has_sky_light: bool,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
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
            return Self::compute_from_chunk_for_sky(store, center, has_sky_light, props_fn);
        }

        let geometry = store.geometry();
        let min_y = geometry.min_y;
        let section_count = geometry.section_count;
        let height_cells = section_count * 16;
        // Unloaded neighbors are treated as fully opaque so sky/block light never leaks in from void air.
        let mut padded_props = vec![BlockLightProps::OPAQUE.pack(); PAD_LAYER_CELLS * height_cells];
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
                for (sec_idx, &view) in sections.iter().enumerate() {
                    let sec_y_base = sec_idx * 16;
                    if fill_padded_section(
                        &mut padded_props,
                        sec_y_base,
                        base_gx,
                        base_gz,
                        view,
                        &props_fn,
                    ) {
                        has_emission = true;
                    }
                }
            }
        }

        Some(compute_padded_3x3(
            min_y,
            section_count,
            has_sky_light,
            &padded_props,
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
        let section_count = sections.len();
        let total_cells = section_count * SECTION_CELLS;
        let mut packed_props = vec![0_u8; total_cells];
        let mut has_emission = false;

        for (sec_idx, &view) in sections.iter().enumerate() {
            let base = sec_idx * SECTION_CELLS;
            let dst = &mut packed_props[base..base + SECTION_CELLS];
            if fill_section_props(dst, view, props_fn) {
                has_emission = true;
            }
        }

        compute_from_packed_props(
            min_y,
            section_count,
            has_sky_light,
            &packed_props,
            has_emission,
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
        Self::compute_from_sampler_for_sky(
            geometry,
            default_has_sky_light(geometry.min_y, geometry.section_count),
            sampler,
        )
    }

    /// Compute full sky and block lighting from a custom `(x, y, z)` sampler with explicit `has_sky_light`.
    pub fn compute_from_sampler_for_sky(
        geometry: DimensionGeometry,
        has_sky_light: bool,
        sampler: impl Fn(u8, i32, u8) -> BlockLightProps,
    ) -> Self {
        let height_cells = geometry.section_count * 16;
        let mut packed_props = vec![0_u8; geometry.section_count * SECTION_CELLS];
        let mut has_emission = false;
        for y_off in 0..height_cells {
            let y = geometry.min_y + y_off as i32;
            let y_base = y_off << 8;
            for z in 0..16_u8 {
                let z_base = y_base | (usize::from(z) << 4);
                for x in 0..16_u8 {
                    let packed = sampler(x, y, z).pack();
                    if (packed >> 4) != 0 {
                        has_emission = true;
                    }
                    packed_props[z_base | usize::from(x)] = packed;
                }
            }
        }
        compute_from_packed_props(
            geometry.min_y,
            geometry.section_count,
            has_sky_light,
            &packed_props,
            has_emission,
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

fn fill_section_props(
    dst: &mut [u8],
    view: ChunkSectionView<'_>,
    props_fn: &impl Fn(BlockState) -> BlockLightProps,
) -> bool {
    let mut has_emission = false;
    match view {
        ChunkSectionView::SingleValue(state) => {
            let packed = props_fn(state).pack();
            if (packed >> 4) != 0 {
                has_emission = true;
            }
            dst.fill(packed);
        }
        ChunkSectionView::Indirect {
            palette,
            bits_per_entry,
            data,
            ..
        } => {
            let mut pal_packed = [0_u8; 256];
            for (i, &state) in palette.iter().enumerate() {
                let packed = props_fn(state).pack();
                if (packed >> 4) != 0 {
                    has_emission = true;
                }
                if let Some(slot) = pal_packed.get_mut(i) {
                    *slot = packed;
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
                    dst[out_idx] = pal_packed.get(pi).copied().unwrap_or(0);
                    out_idx += 1;
                }
            }
        }
        ChunkSectionView::Direct { data, .. } => {
            let mut last: Option<(BlockState, u8)> = None;
            for (cell_idx, &state) in data.iter().enumerate() {
                let packed = match last {
                    Some((prev_state, prev_packed)) if prev_state == state => prev_packed,
                    _ => {
                        let packed = props_fn(state).pack();
                        if (packed >> 4) != 0 {
                            has_emission = true;
                        }
                        last = Some((state, packed));
                        packed
                    }
                };
                dst[cell_idx] = packed;
            }
        }
    }
    has_emission
}

fn fill_padded_section(
    padded_props: &mut [u8],
    sec_y_base: usize,
    base_gx: usize,
    base_gz: usize,
    view: ChunkSectionView<'_>,
    props_fn: &impl Fn(BlockState) -> BlockLightProps,
) -> bool {
    let mut sec_buf = [0_u8; SECTION_CELLS];
    let has_emission = fill_section_props(&mut sec_buf, view, props_fn);
    for ly in 0..16_usize {
        let dst_y_base = (sec_y_base + ly) * PAD_LAYER_CELLS;
        let src_y_base = ly << 8;
        for lz in 0..16_usize {
            let dst_row = dst_y_base + (base_gz + lz) * PAD_COL_STRIDE + base_gx;
            let src_row = src_y_base | (lz << 4);
            padded_props[dst_row..dst_row + 16].copy_from_slice(&sec_buf[src_row..src_row + 16]);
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
    let Some(bytes) = lookup_layer(mask, arrays, layer, section_count + 2) else {
        return 0;
    };
    let cell_idx = ((y_off & 15) << 8) | (usize::from(z) << 4) | usize::from(x);
    let byte = bytes[cell_idx >> 1];
    let nibble = cell_idx & 1;
    (byte >> (4 * nibble)) & 0x0f
}

fn compute_from_packed_props(
    min_y: i32,
    section_count: usize,
    has_sky_light: bool,
    packed_props: &[u8],
    has_emission: bool,
) -> ChunkLightData {
    let height_cells = section_count * 16;
    let total_cells = section_count * SECTION_CELLS;
    let mut queue: VecDeque<u32> = VecDeque::new();

    let (sky_y_mask, empty_sky_y_mask, sky_arrays) = if has_sky_light {
        let mut sky = vec![0_u8; total_cells];
        let mut lowest_sky15_y = [height_cells as u16; 256];

        for (col, lowest_slot) in lowest_sky15_y.iter_mut().enumerate() {
            for y_off in (0..height_cells).rev() {
                let idx = (y_off << 8) | col;
                let opacity = packed_props[idx] & 0x0f;
                if opacity == 0 {
                    sky[idx] = MAX_LIGHT_LEVEL;
                    *lowest_slot = y_off as u16;
                } else {
                    if opacity < MAX_LIGHT_LEVEL {
                        sky[idx] = MAX_LIGHT_LEVEL - opacity;
                    }
                    break;
                }
            }
        }

        for z in 0..16_usize {
            for x in 0..16_usize {
                let col = (z << 4) | x;
                let start_y = usize::from(lowest_sky15_y[col]);
                if start_y > 0 {
                    let hit_idx = ((start_y - 1) << 8) | col;
                    if sky[hit_idx] > 1 {
                        queue.push_back(hit_idx as u32);
                    }
                }
                let mut max_neighbor = start_y;
                if x > 0 {
                    max_neighbor = max_neighbor.max(usize::from(lowest_sky15_y[col - 1]));
                }
                if x < 15 {
                    max_neighbor = max_neighbor.max(usize::from(lowest_sky15_y[col + 1]));
                }
                if z > 0 {
                    max_neighbor = max_neighbor.max(usize::from(lowest_sky15_y[col - 16]));
                }
                if z < 15 {
                    max_neighbor = max_neighbor.max(usize::from(lowest_sky15_y[col + 16]));
                }
                for y_off in start_y..max_neighbor {
                    queue.push_back(((y_off << 8) | col) as u32);
                }
            }
        }

        run_light_bfs(height_cells, packed_props, &mut sky, &mut queue);
        pack_sky_layers(section_count, packed_props, &sky)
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
    for (idx, &packed) in packed_props.iter().enumerate() {
        let emission = packed >> 4;
        if emission > 0 {
            block[idx] = emission;
            if emission > 1 {
                queue.push_back(idx as u32);
            }
        }
    }
    run_light_bfs(height_cells, packed_props, &mut block, &mut queue);

    let (block_y_mask, empty_block_y_mask, block_arrays) = pack_block_layers(section_count, &block);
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

fn compute_padded_3x3(
    min_y: i32,
    section_count: usize,
    has_sky_light: bool,
    padded_props: &[u8],
    has_emission: bool,
) -> ChunkLightData {
    let height_cells = section_count * 16;
    let total_padded = PAD_LAYER_CELLS * height_cells;
    let mut queue: VecDeque<u32> = VecDeque::new();

    let (sky_y_mask, empty_sky_y_mask, sky_arrays) = if has_sky_light {
        let mut sky = vec![0_u8; total_padded];
        let mut lowest_sky15_y = [height_cells as u16; PAD_LAYER_CELLS];

        for (col, lowest_slot) in lowest_sky15_y.iter_mut().enumerate() {
            for y_off in (0..height_cells).rev() {
                let idx = y_off * PAD_LAYER_CELLS + col;
                let opacity = padded_props[idx] & 0x0f;
                if opacity == 0 {
                    sky[idx] = MAX_LIGHT_LEVEL;
                    *lowest_slot = y_off as u16;
                } else {
                    if opacity < MAX_LIGHT_LEVEL {
                        sky[idx] = MAX_LIGHT_LEVEL - opacity;
                    }
                    break;
                }
            }
        }

        for gz in 0..PAD_WIDTH {
            for gx in 0..PAD_WIDTH {
                let col = gz * PAD_COL_STRIDE + gx;
                let start_y = usize::from(lowest_sky15_y[col]);
                if start_y > 0 {
                    let hit_idx = (start_y - 1) * PAD_LAYER_CELLS + col;
                    if sky[hit_idx] > 1 {
                        queue.push_back(hit_idx as u32);
                    }
                }
                let mut max_neighbor = start_y;
                if gx > 0 {
                    max_neighbor = max_neighbor.max(usize::from(lowest_sky15_y[col - 1]));
                }
                if gx + 1 < PAD_WIDTH {
                    max_neighbor = max_neighbor.max(usize::from(lowest_sky15_y[col + 1]));
                }
                if gz > 0 {
                    max_neighbor =
                        max_neighbor.max(usize::from(lowest_sky15_y[col - PAD_COL_STRIDE]));
                }
                if gz + 1 < PAD_WIDTH {
                    max_neighbor =
                        max_neighbor.max(usize::from(lowest_sky15_y[col + PAD_COL_STRIDE]));
                }
                for y_off in start_y..max_neighbor {
                    queue.push_back((y_off * PAD_LAYER_CELLS + col) as u32);
                }
            }
        }

        run_light_bfs_48(height_cells, padded_props, &mut sky, &mut queue);

        let center_props = extract_center_16x16(height_cells, padded_props);
        let center_sky = extract_center_16x16(height_cells, &sky);
        drop(sky);

        pack_sky_layers(section_count, &center_props, &center_sky)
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
    for (idx, &packed) in padded_props.iter().enumerate() {
        let emission = packed >> 4;
        if emission > 0 {
            block[idx] = emission;
            if emission > 1 {
                queue.push_back(idx as u32);
            }
        }
    }
    run_light_bfs_48(height_cells, padded_props, &mut block, &mut queue);
    let center_block = extract_center_16x16(height_cells, &block);
    drop(block);

    let (block_y_mask, empty_block_y_mask, block_arrays) =
        pack_block_layers(section_count, &center_block);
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

fn extract_center_16x16(height_cells: usize, padded: &[u8]) -> Vec<u8> {
    let mut out = vec![0_u8; height_cells * 256];
    for y_off in 0..height_cells {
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

fn run_light_bfs(
    height_cells: usize,
    packed_props: &[u8],
    levels: &mut [u8],
    queue: &mut VecDeque<u32>,
) {
    while let Some(idx_u32) = queue.pop_front() {
        let idx = idx_u32 as usize;
        let level = levels[idx];
        if level <= 1 {
            continue;
        }
        let x = idx & 15;
        let z = (idx >> 4) & 15;
        let y_off = idx >> 8;

        if x > 0 {
            relax_neighbor(idx - 1, level, packed_props, levels, queue);
        }
        if x < 15 {
            relax_neighbor(idx + 1, level, packed_props, levels, queue);
        }
        if z > 0 {
            relax_neighbor(idx - 16, level, packed_props, levels, queue);
        }
        if z < 15 {
            relax_neighbor(idx + 16, level, packed_props, levels, queue);
        }
        if y_off > 0 {
            relax_neighbor(idx - 256, level, packed_props, levels, queue);
        }
        if y_off + 1 < height_cells {
            relax_neighbor(idx + 256, level, packed_props, levels, queue);
        }
    }
}

fn run_light_bfs_48(
    height_cells: usize,
    packed_props: &[u8],
    levels: &mut [u8],
    queue: &mut VecDeque<u32>,
) {
    while let Some(idx_u32) = queue.pop_front() {
        let idx = idx_u32 as usize;
        let level = levels[idx];
        if level <= 1 {
            continue;
        }
        let y_off = idx / PAD_LAYER_CELLS;
        let rem = idx - y_off * PAD_LAYER_CELLS;
        let gz = rem / PAD_COL_STRIDE;
        let gx = rem - gz * PAD_COL_STRIDE;

        if gx > 0 {
            relax_neighbor(idx - 1, level, packed_props, levels, queue);
        }
        if gx + 1 < PAD_WIDTH {
            relax_neighbor(idx + 1, level, packed_props, levels, queue);
        }
        if gz > 0 {
            relax_neighbor(idx - PAD_COL_STRIDE, level, packed_props, levels, queue);
        }
        if gz + 1 < PAD_WIDTH {
            relax_neighbor(idx + PAD_COL_STRIDE, level, packed_props, levels, queue);
        }
        if y_off > 0 {
            relax_neighbor(idx - PAD_LAYER_CELLS, level, packed_props, levels, queue);
        }
        if y_off + 1 < height_cells {
            relax_neighbor(idx + PAD_LAYER_CELLS, level, packed_props, levels, queue);
        }
    }
}

#[inline]
fn relax_neighbor(
    n_idx: usize,
    source_level: u8,
    packed_props: &[u8],
    levels: &mut [u8],
    queue: &mut VecDeque<u32>,
) {
    let opacity = packed_props[n_idx] & 0x0f;
    if opacity >= MAX_LIGHT_LEVEL {
        return;
    }
    let next = source_level.saturating_sub(opacity.max(1));
    if next > levels[n_idx] {
        levels[n_idx] = next;
        if next > 1 {
            queue.push_back(n_idx as u32);
        }
    }
}

fn pack_section_nibbles(cells: &[u8]) -> Option<[u8; LIGHT_LAYER_BYTES]> {
    let mut out = [0_u8; LIGHT_LAYER_BYTES];
    let mut non_zero = false;
    for (dst, pair) in out.iter_mut().zip(cells.chunks_exact(2)) {
        let byte = (pair[0] & 0x0f) | ((pair[1] & 0x0f) << 4);
        if byte != 0 {
            non_zero = true;
        }
        *dst = byte;
    }
    non_zero.then_some(out)
}

fn pack_sky_layers(
    section_count: usize,
    packed_props: &[u8],
    sky: &[u8],
) -> (u32, u32, Vec<[u8; LIGHT_LAYER_BYTES]>) {
    let layer_count = section_count + 2;
    let mut present_mask = 0_u32;
    let mut empty_mask = 0_u32;
    let mut arrays = Vec::new();

    // Layer 0: bottom padding below min_y.
    let mut bottom = [0_u8; LIGHT_CELLS_PER_LAYER];
    let mut bottom_non_zero = false;
    for col in 0..256_usize {
        let level = sky[col];
        let is_open_void = level == MAX_LIGHT_LEVEL && (packed_props[col] & 0x0f) == 0;
        if is_open_void {
            bottom_non_zero = true;
            for ly in 0..16_usize {
                bottom[(ly << 8) | col] = MAX_LIGHT_LEVEL;
            }
        } else if level > 1 {
            bottom_non_zero = true;
            for ly in (0..16_usize).rev() {
                let falloff = (16 - ly) as u8;
                let v = level.saturating_sub(falloff);
                if v == 0 {
                    break;
                }
                bottom[(ly << 8) | col] = v;
            }
        }
    }
    if bottom_non_zero && let Some(packed) = pack_section_nibbles(&bottom) {
        present_mask |= 1;
        arrays.push(packed);
    } else {
        empty_mask |= 1;
    }

    // Layers 1..=section_count: chunk sections.
    for sec in 0..section_count {
        let start = sec * SECTION_CELLS;
        let bit = 1_u32 << (sec + 1);
        if let Some(packed) = pack_section_nibbles(&sky[start..start + SECTION_CELLS]) {
            present_mask |= bit;
            arrays.push(packed);
        } else {
            empty_mask |= bit;
        }
    }

    // Top layer: top padding above max_y - 1 (always full sky 15).
    present_mask |= 1_u32 << (layer_count - 1);
    arrays.push([0xff; LIGHT_LAYER_BYTES]);

    (present_mask, empty_mask, arrays)
}

fn pack_block_layers(
    section_count: usize,
    block: &[u8],
) -> (u32, u32, Vec<[u8; LIGHT_LAYER_BYTES]>) {
    let layer_count = section_count + 2;
    let height_cells = section_count * 16;
    let mut present_mask = 0_u32;
    let mut empty_mask = 0_u32;
    let mut arrays = Vec::new();

    // Layer 0: bleed downward from min_y.
    let mut bottom = [0_u8; LIGHT_CELLS_PER_LAYER];
    let mut bottom_non_zero = false;
    for col in 0..256_usize {
        let level = block[col];
        if level > 1 {
            bottom_non_zero = true;
            for ly in (0..16_usize).rev() {
                let falloff = (16 - ly) as u8;
                let v = level.saturating_sub(falloff);
                if v == 0 {
                    break;
                }
                bottom[(ly << 8) | col] = v;
            }
        }
    }
    if bottom_non_zero && let Some(packed) = pack_section_nibbles(&bottom) {
        present_mask |= 1;
        arrays.push(packed);
    } else {
        empty_mask |= 1;
    }

    // Layers 1..=section_count: chunk sections.
    for sec in 0..section_count {
        let start = sec * SECTION_CELLS;
        let bit = 1_u32 << (sec + 1);
        if let Some(packed) = pack_section_nibbles(&block[start..start + SECTION_CELLS]) {
            present_mask |= bit;
            arrays.push(packed);
        } else {
            empty_mask |= bit;
        }
    }

    // Top layer: bleed upward from max_y - 1.
    let top_row_start = (height_cells - 1) << 8;
    let mut top = [0_u8; LIGHT_CELLS_PER_LAYER];
    let mut top_non_zero = false;
    for col in 0..256_usize {
        let level = block[top_row_start | col];
        if level > 1 {
            top_non_zero = true;
            for ly in 0..16_usize {
                let falloff = (ly + 1) as u8;
                let v = level.saturating_sub(falloff);
                if v == 0 {
                    break;
                }
                top[(ly << 8) | col] = v;
            }
        }
    }
    let top_bit = 1_u32 << (layer_count - 1);
    if top_non_zero && let Some(packed) = pack_section_nibbles(&top) {
        present_mask |= top_bit;
        arrays.push(packed);
    } else {
        empty_mask |= top_bit;
    }

    (present_mask, empty_mask, arrays)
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

        // Enclose a long stone tunnel at y = 10..=12 spanning x = 12..=31 (across chunk border x=15/16)
        // and z = 7..=9 so sky light stays 0 inside and torch at (15, 11, 8) illuminates right chunk.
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
        // Seamless drop across chunk boundary: x=15 -> 14, x=0 of right chunk -> 13, x=1 -> 12 ... x=12 -> 1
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

        // Solid stone floor at y = 60 across all loaded chunks, and solid stone roof at y = 70
        // covering x >= 16 (roof_chunk and its N/S/E neighbors) so skylight only enters from open_chunk (x < 16).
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

        // Open chunk at x=15 has sky=15 down to y=61; roof_chunk at x=0 (world x=16) gets sky=14!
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

        let end_light =
            ChunkLightData::compute_with_neighbors_for_sky(&store, pos, false, test_props)
                .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(end_light.sky_y_mask(), 0);
        assert_eq!(end_light.sky_light(0, 200, 0), 0);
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

        // Seal roof at y=70 and floor at y=60 in both loaded chunks, leaving x=0..31 y=61..69 dark.
        // Unloaded chunk (-1, 0) at x=-1 must NOT leak sky light through x=0 edge.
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
        // Also seal east wall in loaded_neighbor at x=31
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
}
