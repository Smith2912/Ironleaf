//! Nibble-packed 16x16x16 BFS sky + block lighting engine matching Minecraft 26.3
//! `DataLayer` (YZX nibble layout, low nibble even, high nibble odd) and 26-layer layout.

use std::collections::VecDeque;

use ironleaf_model::{BlockState, ChunkPos};

use crate::{CHUNK_MIN_Y, CHUNK_SECTION_COUNT, ChunkSectionView, ChunkStore, SECTION_CELLS};

pub const LIGHT_LAYER_COUNT: usize = CHUNK_SECTION_COUNT + 2;
pub const LIGHT_LAYER_BYTES: usize = 2048;
pub const LIGHT_CELLS_PER_LAYER: usize = 4096;
pub const CHUNK_HEIGHT_CELLS: usize = CHUNK_SECTION_COUNT * 16;
pub const CHUNK_TOTAL_CELLS: usize = 16 * CHUNK_HEIGHT_CELLS * 16;
pub const MAX_LIGHT_LEVEL: u8 = 15;
pub const ALL_LIGHT_LAYERS_MASK: u32 = (1_u32 << LIGHT_LAYER_COUNT) - 1;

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

/// 26-layer nibble-packed sky and block lighting for one 16x384x16 chunk column
/// (layer `0` = bottom padding below `y = -64`, layers `1..=24` = chunk sections,
/// layer `25` = top padding above `y = 319`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkLightData {
    sky_y_mask: u32,
    block_y_mask: u32,
    empty_sky_y_mask: u32,
    empty_block_y_mask: u32,
    sky_arrays: Vec<[u8; LIGHT_LAYER_BYTES]>,
    block_arrays: Vec<[u8; LIGHT_LAYER_BYTES]>,
}

impl ChunkLightData {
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

    /// Returns the 2048-byte `DataLayer` for `layer` in `0..26`, or `None` if all-zero/empty.
    pub fn sky_layer(&self, layer: usize) -> Option<&[u8; LIGHT_LAYER_BYTES]> {
        lookup_layer(self.sky_y_mask, &self.sky_arrays, layer)
    }

    /// Returns the 2048-byte `DataLayer` for `layer` in `0..26`, or `None` if all-zero/empty.
    pub fn block_layer(&self, layer: usize) -> Option<&[u8; LIGHT_LAYER_BYTES]> {
        lookup_layer(self.block_y_mask, &self.block_arrays, layer)
    }

    /// Reads the sky light level `[0, 15]` at chunk-local `(x, y, z)` (`x, z` in `0..16`, `y` in `-64..320`).
    pub fn sky_light(&self, x: u8, y: i32, z: u8) -> u8 {
        read_chunk_nibble(self.sky_y_mask, &self.sky_arrays, x, y, z)
    }

    /// Reads the block light level `[0, 15]` at chunk-local `(x, y, z)` (`x, z` in `0..16`, `y` in `-64..320`).
    pub fn block_light(&self, x: u8, y: i32, z: u8) -> u8 {
        read_chunk_nibble(self.block_y_mask, &self.block_arrays, x, y, z)
    }

    /// Exact heap byte footprint of the stored non-empty light arrays.
    pub fn resident_memory_bytes(&self) -> usize {
        (self.sky_arrays.capacity() + self.block_arrays.capacity()) * LIGHT_LAYER_BYTES
    }

    /// Compute full sky and block lighting from a loaded chunk in `ChunkStore`.
    pub fn compute_from_chunk(
        store: &ChunkStore,
        position: ChunkPos,
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Option<Self> {
        let sections = store.chunk_sections(position)?;
        Some(Self::compute_from_sections(&sections, props_fn))
    }

    /// Compute full sky and block lighting directly from 24 paletted `ChunkSectionView`s.
    pub fn compute_from_sections(
        sections: &[ChunkSectionView<'_>; CHUNK_SECTION_COUNT],
        props_fn: impl Fn(BlockState) -> BlockLightProps,
    ) -> Self {
        let mut packed_props = vec![0_u8; CHUNK_TOTAL_CELLS];
        let mut has_emission = false;

        for (sec_idx, &view) in sections.iter().enumerate() {
            let base = sec_idx * SECTION_CELLS;
            let dst = &mut packed_props[base..base + SECTION_CELLS];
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
        }

        compute_from_packed_props(&packed_props, has_emission)
    }

    /// Compute full sky and block lighting from a custom `(x, y, z)` block property sampler.
    pub fn compute_from_sampler(sampler: impl Fn(u8, i32, u8) -> BlockLightProps) -> Self {
        let mut packed_props = vec![0_u8; CHUNK_TOTAL_CELLS];
        let mut has_emission = false;
        for y_off in 0..CHUNK_HEIGHT_CELLS {
            let y = CHUNK_MIN_Y + y_off as i32;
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
        compute_from_packed_props(&packed_props, has_emission)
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
fn lookup_layer(
    mask: u32,
    arrays: &[[u8; LIGHT_LAYER_BYTES]],
    layer: usize,
) -> Option<&[u8; LIGHT_LAYER_BYTES]> {
    if layer >= LIGHT_LAYER_COUNT {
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
fn read_chunk_nibble(mask: u32, arrays: &[[u8; LIGHT_LAYER_BYTES]], x: u8, y: i32, z: u8) -> u8 {
    if x >= 16 || z >= 16 || !(CHUNK_MIN_Y..CHUNK_MIN_Y + CHUNK_HEIGHT_CELLS as i32).contains(&y) {
        return 0;
    }
    let y_off = (y - CHUNK_MIN_Y) as usize;
    let layer = (y_off >> 4) + 1;
    let Some(bytes) = lookup_layer(mask, arrays, layer) else {
        return 0;
    };
    let cell_idx = ((y_off & 15) << 8) | (usize::from(z) << 4) | usize::from(x);
    let byte = bytes[cell_idx >> 1];
    let nibble = cell_idx & 1;
    (byte >> (4 * nibble)) & 0x0f
}

fn compute_from_packed_props(packed_props: &[u8], has_emission: bool) -> ChunkLightData {
    let mut sky = vec![0_u8; CHUNK_TOTAL_CELLS];
    let mut lowest_sky15_y = [CHUNK_HEIGHT_CELLS as u16; 256];

    // 1. Fast top-down sky column pass: 15 straight down through opacity == 0.
    for (col, lowest_slot) in lowest_sky15_y.iter_mut().enumerate() {
        for y_off in (0..CHUNK_HEIGHT_CELLS).rev() {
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

    // 2. Seed sky BFS only at column stop boundaries and overhang edges.
    let mut queue: VecDeque<u32> = VecDeque::new();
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

    run_light_bfs(packed_props, &mut sky, &mut queue);

    // 3. Pack 26 sky layers (bottom pad + 24 sections + top pad = 0xff).
    let (sky_y_mask, empty_sky_y_mask, sky_arrays) = pack_sky_layers(packed_props, &sky);

    // 4. Zero-emissive fast path: skip block-light allocation & BFS completely.
    if !has_emission {
        return ChunkLightData {
            sky_y_mask,
            block_y_mask: 0,
            empty_sky_y_mask,
            empty_block_y_mask: ALL_LIGHT_LAYERS_MASK,
            sky_arrays,
            block_arrays: Vec::new(),
        };
    }

    // 5. Bounded 6-neighbor block-light BFS when emission > 0 exists.
    let mut block = vec![0_u8; CHUNK_TOTAL_CELLS];
    for (idx, &packed) in packed_props.iter().enumerate() {
        let emission = packed >> 4;
        if emission > 0 {
            block[idx] = emission;
            if emission > 1 {
                queue.push_back(idx as u32);
            }
        }
    }
    run_light_bfs(packed_props, &mut block, &mut queue);

    let (block_y_mask, empty_block_y_mask, block_arrays) = pack_block_layers(&block);
    ChunkLightData {
        sky_y_mask,
        block_y_mask,
        empty_sky_y_mask,
        empty_block_y_mask,
        sky_arrays,
        block_arrays,
    }
}

fn run_light_bfs(packed_props: &[u8], levels: &mut [u8], queue: &mut VecDeque<u32>) {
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
        if y_off + 1 < CHUNK_HEIGHT_CELLS {
            relax_neighbor(idx + 256, level, packed_props, levels, queue);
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

fn pack_sky_layers(packed_props: &[u8], sky: &[u8]) -> (u32, u32, Vec<[u8; LIGHT_LAYER_BYTES]>) {
    let mut present_mask = 0_u32;
    let mut empty_mask = 0_u32;
    let mut arrays = Vec::new();

    // Layer 0: bottom padding below y = -64.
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

    // Layers 1..=24: chunk sections 0..24.
    for sec in 0..CHUNK_SECTION_COUNT {
        let start = sec * SECTION_CELLS;
        let bit = 1_u32 << (sec + 1);
        if let Some(packed) = pack_section_nibbles(&sky[start..start + SECTION_CELLS]) {
            present_mask |= bit;
            arrays.push(packed);
        } else {
            empty_mask |= bit;
        }
    }

    // Layer 25: top padding above y = 319 (always full sky 15).
    present_mask |= 1_u32 << (LIGHT_LAYER_COUNT - 1);
    arrays.push([0xff; LIGHT_LAYER_BYTES]);

    (present_mask, empty_mask, arrays)
}

fn pack_block_layers(block: &[u8]) -> (u32, u32, Vec<[u8; LIGHT_LAYER_BYTES]>) {
    let mut present_mask = 0_u32;
    let mut empty_mask = 0_u32;
    let mut arrays = Vec::new();

    // Layer 0: bleed downward from y = -64.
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

    // Layers 1..=24: chunk sections 0..24.
    for sec in 0..CHUNK_SECTION_COUNT {
        let start = sec * SECTION_CELLS;
        let bit = 1_u32 << (sec + 1);
        if let Some(packed) = pack_section_nibbles(&block[start..start + SECTION_CELLS]) {
            present_mask |= bit;
            arrays.push(packed);
        } else {
            empty_mask |= bit;
        }
    }

    // Layer 25: bleed upward from y = 319.
    let top_row_start = (CHUNK_HEIGHT_CELLS - 1) << 8;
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
    let top_bit = 1_u32 << (LIGHT_LAYER_COUNT - 1);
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
    use ironleaf_model::{BlockPos, BlockWorld};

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
        // (x=0, y=0, z=0) -> idx 0 (even -> low nibble)
        cells[0] = 5;
        // (x=1, y=0, z=0) -> idx 1 (odd -> high nibble)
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
        // Solid bedrock floor at y = -64 and stone up to y = 60, leaving buried cave at y = 10..15.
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
        // Overhang roof at y = 70 covering x in 4..=15, z in 0..=15 (open to sky at x = 3!).
        for x in 4..16_u8 {
            for z in 0..16_u8 {
                entries.push((LocalBlockPos { x, y: 70, z }, STONE));
            }
        }
        // Isolated 1x1 leaf shaft at (x=1, z=1) with stone walls/floor at y=68..=70 so open-sky
        // air cannot leak horizontally around the leaf block.
        entries.push((LocalBlockPos { x: 1, y: 70, z: 1 }, LEAVES));
        entries.push((LocalBlockPos { x: 1, y: 68, z: 1 }, STONE));
        for y in 69..=70 {
            for (sx, sz) in [(0, 1), (2, 1), (1, 0), (1, 2)] {
                entries.push((LocalBlockPos { x: sx, y, z: sz }, STONE));
            }
        }
        // Isolated 1x1 3-deep water shaft at (x=1, z=5, y=68..=70) with stone floor at y=67
        // and stone side walls at y=68..=70.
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

        // Zero-emissive fast path: all 26 block layers marked empty, zero block arrays.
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

        // Open sky above surface = 15.
        assert_eq!(light.sky_light(0, 80, 0), 15);
        assert_eq!(light.sky_light(3, 65, 8), 15);
        // Solid stone = 0.
        assert_eq!(light.sky_light(0, 60, 0), 0);
        // Buried cave = 0.
        assert_eq!(light.sky_light(7, 12, 7), 0);
        // Overhang horizontal falloff: x=3 has 15 -> x=4 has 14 -> x=5 has 13 -> x=15 has 3.
        assert_eq!(light.sky_light(4, 65, 8), 14);
        assert_eq!(light.sky_light(5, 65, 8), 13);
        assert_eq!(light.sky_light(15, 65, 8), 3);
        // Leaf attenuation (opacity = 1): y=71 is 15, leaf at y=70 is 14, air at y=69 is 13.
        assert_eq!(light.sky_light(1, 71, 1), 15);
        assert_eq!(light.sky_light(1, 70, 1), 14);
        assert_eq!(light.sky_light(1, 69, 1), 13);
        // 3-deep water column at (1, y, 5): 14, 13, 12.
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
        // Build stone enclosure at y = 0..=4 and place torch inside at (8, 1, 8).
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
        // Enclosed room has sky_light = 0, block_light radiates 14 -> 13 -> 12.
        assert_eq!(light.sky_light(8, 1, 8), 0);
        assert_eq!(light.block_light(8, 1, 8), 14);
        assert_eq!(light.block_light(9, 1, 8), 13);
        assert_eq!(light.block_light(10, 1, 8), 12);
        assert_eq!(light.block_light(8, 3, 8), 12);
        // Outside roof (y = 5) is blocked by stone -> block_light = 0, sky_light = 15.
        assert_eq!(light.block_light(8, 5, 8), 0);
        assert_eq!(light.sky_light(8, 5, 8), 15);

        // Glowstone (opacity=15, emission=15) emits 14 to adjacent air while blocking sky.
        store.set_block(BlockPos { x: 8, y: 1, z: 8 }, GLOWSTONE)?;
        let glow_light = relight_chunk(&store, pos, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(glow_light.block_light(8, 1, 8), 15);
        assert_eq!(glow_light.block_light(9, 1, 8), 14);
        assert_eq!(glow_light.block_light(10, 1, 8), 13);

        // Removing the light source clears block light back to empty mask.
        store.set_block(BlockPos { x: 8, y: 1, z: 8 }, AIR)?;
        let cleared = relight_chunk(&store, pos, test_props)
            .ok_or(ironleaf_model::WorldError::Unavailable)?;
        assert_eq!(cleared.block_y_mask(), 0);
        assert_eq!(cleared.empty_block_y_mask(), ALL_LIGHT_LAYERS_MASK);
        assert!(cleared.block_arrays().is_empty());
        Ok(())
    }
}
