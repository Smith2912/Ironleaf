//! Original bounded sparse storage for one dimension context.
//!
//! The 16-cell horizontal partition is an original policy, not a claim of
//! compatibility with a particular game release or persisted world format.

pub mod admitted_snapshot_export;
pub mod amplitude_plan;
pub mod blended_noise;
pub mod block_updates;
pub mod chunk_light;
pub mod chunk_output;
pub mod chunk_output_envelope;
pub mod compensated_sum;
pub mod density_program;
pub mod dimensions;
pub mod flat;
pub mod generation;
pub use ironleaf_model::java_numeric;
pub mod named_octave_seed;
pub mod noise_octaves;
pub mod normal_block_interpolation;
pub mod normal_corner_coordinates;
pub mod normal_corner_volume;
pub mod normal_deviation;
pub mod normal_factor;
pub mod normal_native_cavern_density;
pub mod normal_native_caves_context;
pub mod normal_native_sloped_cheese;
pub mod normal_noise;
pub mod normal_planar_terrain;
pub mod normal_spline_volume;
pub mod normal_surface_preview;
pub mod overworld_biomes;
pub mod overworld_cave_entrances;
pub mod overworld_caves;
pub mod overworld_climate;
pub mod overworld_environment;
pub mod overworld_router;
pub mod overworld_shape;
pub mod overworld_sloped_cheese;
pub mod overworld_spaghetti2d;
pub mod overworld_terrain;
pub mod overworld_underground;
pub mod overworld_underground_inputs;
pub mod perlin_construction;
pub mod perlin_noise;
pub mod positional_random;
pub mod snapshot;
pub mod terrain_offset;
pub mod terrain_shape;
mod terrain_spline_core;
pub mod unadjusted_normal_construction;
pub mod unadjusted_normal_sampler;
pub mod unadjusted_normalization;
pub mod unadjusted_parameters;
pub mod vanilla_biomes;
pub mod vanilla_carvers;
pub mod vanilla_density;
pub mod vanilla_features;
pub mod vanilla_generator;
pub mod vanilla_noise_defs;
pub mod vanilla_router;
pub mod vanilla_structures;
pub mod vanilla_surface_rules;
pub mod world_random_state;
pub use ironleaf_model::xoroshiro;

use std::{collections::BTreeMap, sync::Arc};

use ironleaf_model::{
    BlockPos, BlockState, BlockWorld, ChunkPos, DimensionGeometry, VanillaBlockState, WorldError,
};

pub const CHUNK_WIDTH: i32 = 16;
pub const CHUNK_SECTION_COUNT: usize = 24;
pub const CHUNK_MIN_Y: i32 = -64;
pub const CHUNK_MAX_Y: i32 = 320;
pub const SECTION_HEIGHT: i32 = 16;
pub const SECTION_CELLS: usize = 4096;

/// Local horizontal coordinates, with the world's signed vertical coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalBlockPos {
    pub x: u8,
    pub y: i32,
    pub z: u8,
}

/// Euclidean partition ensures negative positions belong to the proper chunk.
pub fn chunk_position(position: BlockPos) -> ChunkPos {
    ChunkPos {
        x: position.x.div_euclid(CHUNK_WIDTH),
        z: position.z.div_euclid(CHUNK_WIDTH),
    }
}

pub fn local_position(position: BlockPos) -> LocalBlockPos {
    LocalBlockPos {
        x: position.x.rem_euclid(CHUNK_WIDTH) as u8,
        y: position.y,
        z: position.z.rem_euclid(CHUNK_WIDTH) as u8,
    }
}

/// An owned, ordered view of one loaded chunk at the time of capture.
/// Missing entries represent `default_state`; this is not a disk format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkSnapshot {
    pub position: ChunkPos,
    pub default_state: BlockState,
    pub entries: Vec<(LocalBlockPos, BlockState)>,
}

/// Bounded snapshot copying errors; existing snapshot_chunk remains unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotCaptureError {
    Unavailable,
    Capacity,
    AllocationCapacity,
}

/// Validation failures for the original in-memory snapshot policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotError {
    World(WorldError),
    InvalidLocalCoordinate {
        position: LocalBlockPos,
    },
    DuplicateEntry {
        position: LocalBlockPos,
    },
    DefaultStateMismatch {
        expected: BlockState,
        actual: BlockState,
    },
    RedundantDefaultEntry {
        position: LocalBlockPos,
    },
}

/// Zero-allocation borrow of one 16x16x16 section inside a loaded chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkSectionView<'a> {
    SingleValue(BlockState),
    Indirect {
        palette: &'a [BlockState],
        bits_per_entry: u8,
        data: &'a [u64],
        non_default: u16,
    },
    Direct {
        data: &'a [BlockState; SECTION_CELLS],
        non_default: u16,
    },
}

impl ChunkSectionView<'_> {
    /// Number of cells in this section that differ from `default_state`.
    pub fn non_default(self, default_state: BlockState) -> u16 {
        match self {
            Self::SingleValue(state) => {
                if state == default_state {
                    0
                } else {
                    SECTION_CELLS as u16
                }
            }
            Self::Indirect { non_default, .. } | Self::Direct { non_default, .. } => non_default,
        }
    }

    /// Read a block at YZX linear index `0..4096`.
    pub fn get_yzx(self, index: usize) -> Option<BlockState> {
        if index >= SECTION_CELLS {
            return None;
        }
        Some(match self {
            Self::SingleValue(state) => state,
            Self::Indirect {
                palette,
                bits_per_entry,
                data,
                ..
            } => {
                let pi = read_packed(data, bits_per_entry, index);
                palette.get(pi).copied().unwrap_or(BlockState(0))
            }
            Self::Direct { data, .. } => data[index],
        })
    }

    /// Read a block at section-local coordinates `x`, `local_y`, `z` in `0..16`.
    pub fn get(self, x: u8, local_y: u8, z: u8) -> Option<BlockState> {
        if x >= 16 || local_y >= 16 || z >= 16 {
            return None;
        }
        let idx = (usize::from(local_y) << 8) | (usize::from(z) << 4) | usize::from(x);
        self.get_yzx(idx)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PalettedSection {
    SingleValue(BlockState),
    Indirect {
        palette: Vec<BlockState>,
        bits_per_entry: u8,
        data: Box<[u64]>,
        non_default: u16,
    },
    Direct {
        data: Box<[BlockState; SECTION_CELLS]>,
        non_default: u16,
    },
}

#[inline]
fn bits_for_palette_len(len: usize) -> u8 {
    if len <= 16 {
        4
    } else if len <= 32 {
        5
    } else if len <= 64 {
        6
    } else if len <= 128 {
        7
    } else {
        8
    }
}

#[inline]
fn words_for_bits(bits: u8) -> usize {
    let lanes = 64 / usize::from(bits);
    SECTION_CELLS.div_ceil(lanes)
}

#[inline]
fn read_packed(data: &[u64], bits: u8, idx: usize) -> usize {
    if bits == 4 {
        // A full word of nibbles, by far the most common terrain palette.
        return data
            .get(idx >> 4)
            .map_or(0, |&w| ((w >> ((idx & 15) * 4)) & 15) as usize);
    }
    let bits_usize = usize::from(bits);
    let lanes = 64 / bits_usize;
    let word_idx = idx / lanes;
    let lane = idx % lanes;
    let mask = (1_u64 << bits_usize) - 1;
    data.get(word_idx)
        .map_or(0, |&w| ((w >> (lane * bits_usize)) & mask) as usize)
}

#[inline]
fn write_packed(data: &mut [u64], bits: u8, idx: usize, pal_idx: usize) {
    let bits_usize = usize::from(bits);
    let lanes = 64 / bits_usize;
    let word_idx = idx / lanes;
    let lane = idx % lanes;
    let shift = lane * bits_usize;
    let mask = (1_u64 << bits_usize) - 1;
    if let Some(word) = data.get_mut(word_idx) {
        *word = (*word & !(mask << shift)) | (((pal_idx as u64) & mask) << shift);
    }
}

fn new_direct_buffer(fill: BlockState) -> Box<[BlockState; SECTION_CELLS]> {
    let boxed = vec![fill; SECTION_CELLS].into_boxed_slice();
    match boxed.try_into() {
        Ok(arr) => arr,
        Err(_) => Box::new([fill; SECTION_CELLS]),
    }
}

impl PalettedSection {
    fn as_view(&self) -> ChunkSectionView<'_> {
        match self {
            Self::SingleValue(state) => ChunkSectionView::SingleValue(*state),
            Self::Indirect {
                palette,
                bits_per_entry,
                data,
                non_default,
            } => ChunkSectionView::Indirect {
                palette,
                bits_per_entry: *bits_per_entry,
                data,
                non_default: *non_default,
            },
            Self::Direct { data, non_default } => ChunkSectionView::Direct {
                data,
                non_default: *non_default,
            },
        }
    }

    fn non_default(&self, default_state: BlockState) -> u16 {
        self.as_view().non_default(default_state)
    }

    fn get(&self, idx: usize, default_state: BlockState) -> BlockState {
        self.as_view().get_yzx(idx).unwrap_or(default_state)
    }

    /// Consume a 16-high band of a validated Y-fast generator buffer. Visit
    /// X/Y/Z in snapshot order so palette indices and wire bytes stay stable.
    fn from_terrain(blocks: &[VanillaBlockState], height: usize, base: usize) -> Self {
        let first = blocks[base].0;
        let uniform = blocks.chunks_exact(height).all(|column| {
            column[base..base + 16]
                .iter()
                .fold(0_u32, |bits, s| bits | (s.0 ^ first))
                == 0
        });
        if uniform {
            return Self::SingleValue(BlockState(first));
        }

        if let Some(section) = Self::four_bit_terrain(blocks, height, base) {
            return section;
        }
        let air = BlockState(0);
        let mut section = Self::SingleValue(air);
        for x in 0..16 {
            for y in 0..16 {
                let start = x * height + base + y;
                for z in 0..16 {
                    let state = BlockState(blocks[start + z * 16 * height].0);
                    if state != air {
                        section.insert_fresh((y << 8) | (z << 4) | x, state, air);
                    }
                }
            }
        }
        section
    }

    // Most bands fit in a four-bit palette. The output word contains
    // one X row, so every visit inserts exactly one previously empty
    // nibble. Cache collisions only cause a short palette lookup.
    fn four_bit_terrain(blocks: &[VanillaBlockState], height: usize, base: usize) -> Option<Self> {
        let mut palette = [BlockState(0); 16];
        let mut reverse = [0_u8; 64];
        let mut len = 1;
        let mut data = [0_u64; 256];
        let mut non_default = 0;
        let mut lookup = |state: BlockState| -> Option<u64> {
            let key = state.0 as usize & 63;
            let mut index = usize::from(reverse[key]);
            if palette[index] != state {
                index = palette[..len]
                    .iter()
                    .position(|&s| s == state)
                    .unwrap_or(len);
                if index == len {
                    *palette.get_mut(len)? = state;
                    len += 1;
                }
                reverse[key] = index as u8;
            }
            Some(index as u64)
        };
        for x in 0..16 {
            let shift = x * 4;
            let mut repeated = [0_u64; 16];
            let mut mixed = 0_u32;
            // Visit Y=0 in order, then broadcast only columns that never
            // change. The others keep the exact X/Y/Z palette encounter order.
            for z in 0..16 {
                let start = (x + 16 * z) * height + base;
                let column = &blocks[start..start + 16];
                let state = BlockState(column[0].0);
                let bits = lookup(state)? << shift;
                if column.iter().fold(0, |d, v| d | (v.0 ^ state.0)) == 0 {
                    repeated[z] = bits;
                    non_default += u16::from(bits != 0) * 16;
                } else {
                    mixed |= 1 << z;
                    data[z] |= bits;
                    non_default += u16::from(bits != 0);
                }
            }
            for row in data.as_chunks_mut::<16>().0 {
                for z in 0..16 {
                    row[z] |= repeated[z];
                }
            }
            if mixed == 0 {
                continue;
            }
            for y in 1..16 {
                let start = x * height + base + y;
                let mut columns = mixed;
                while columns != 0 {
                    let z = columns.trailing_zeros() as usize;
                    columns &= columns - 1;
                    let state = BlockState(blocks[start + z * 16 * height].0);
                    if state.0 != 0 {
                        data[y * 16 + z] |= lookup(state)? << shift;
                        non_default += 1;
                    }
                }
            }
        }
        Some(Self::Indirect {
            palette: palette[..len].to_vec(),
            bits_per_entry: 4,
            data: Box::new(data),
            non_default,
        })
    }

    #[cfg(test)]
    fn scalar_terrain(blocks: &[VanillaBlockState], height: usize, base: usize) -> Option<Self> {
        let mut palette = [BlockState(0); 16];
        let mut reverse = [0_u8; 64];
        let mut len = 1;
        let mut data = [0_u64; 256];
        let mut non_default = 0;
        for x in 0..16 {
            let shift = x * 4;
            for y in 0..16 {
                let start = x * height + base + y;
                for z in 0..16 {
                    let state = BlockState(blocks[start + z * 16 * height].0);
                    if state.0 == 0 {
                        continue;
                    }
                    let key = state.0 as usize & 63;
                    let mut index = usize::from(reverse[key]);
                    if palette[index] != state {
                        index = palette[..len]
                            .iter()
                            .position(|&s| s == state)
                            .unwrap_or(len);
                        if index == len {
                            *palette.get_mut(len)? = state;
                            len += 1;
                        }
                        reverse[key] = index as u8;
                    }
                    data[y * 16 + z] |= (index as u64) << shift;
                    non_default += 1;
                }
            }
        }
        Some(Self::Indirect {
            palette: palette[..len].to_vec(),
            bits_per_entry: 4,
            data: Box::new(data),
            non_default,
        })
    }

    // Strictly sorted snapshot entries visit each cell only once. In a
    // fresh four-bit section the unwritten nibble is zero. Leave initial
    // allocation, palette growth and wider sections to the ordinary setter.
    #[inline]
    fn insert_fresh(&mut self, idx: usize, state: BlockState, default_state: BlockState) {
        if let Self::Indirect {
            palette,
            bits_per_entry: 4,
            data,
            non_default,
        } = self
            && palette.first() == Some(&default_state)
            && let Some(pi) = palette.iter().position(|&s| s == state)
        {
            let shift = (idx & 15) * 4;
            debug_assert_eq!((data[idx >> 4] >> shift) & 15, 0);
            data[idx >> 4] |= (pi as u64) << shift;
            *non_default += 1;
            return;
        }
        self.set(idx, state, default_state);
    }

    fn set(&mut self, idx: usize, state: BlockState, default_state: BlockState) -> BlockState {
        match self {
            Self::SingleValue(prev_ref) => {
                let prev = *prev_ref;
                if prev == state {
                    return prev;
                }
                let mut data = vec![0_u64; words_for_bits(4)].into_boxed_slice();
                write_packed(&mut data, 4, idx, 1);
                let non_default = if prev == default_state {
                    1
                } else if state == default_state {
                    (SECTION_CELLS - 1) as u16
                } else {
                    SECTION_CELLS as u16
                };
                *self = Self::Indirect {
                    palette: vec![prev, state],
                    bits_per_entry: 4,
                    data,
                    non_default,
                };
                prev
            }
            Self::Indirect {
                palette,
                bits_per_entry,
                data,
                non_default,
            } => {
                let old_pi = read_packed(data, *bits_per_entry, idx);
                let prev = palette.get(old_pi).copied().unwrap_or(default_state);
                if prev == state {
                    return prev;
                }
                if prev == default_state {
                    *non_default += 1;
                } else if state == default_state {
                    *non_default -= 1;
                }
                if *non_default == 0 {
                    *self = Self::SingleValue(default_state);
                    return prev;
                }
                if let Some(new_pi) = palette.iter().position(|&s| s == state) {
                    write_packed(data, *bits_per_entry, idx, new_pi);
                    return prev;
                }
                let cap = 1_usize << usize::from(*bits_per_entry);
                if palette.len() < cap {
                    let new_pi = palette.len();
                    palette.push(state);
                    write_packed(data, *bits_per_entry, idx, new_pi);
                    return prev;
                }
                // Palette is at current bit-width capacity; try compacting unused entries first.
                let mut used = [false; 256];
                let mut used_count = 0_usize;
                for cell in 0..SECTION_CELLS {
                    if cell == idx {
                        continue;
                    }
                    let pi = read_packed(data, *bits_per_entry, cell);
                    if let Some(slot) = used.get_mut(pi)
                        && !*slot
                    {
                        *slot = true;
                        used_count += 1;
                    }
                }
                if used_count == 1 {
                    let other_pi = used
                        .iter()
                        .take(palette.len())
                        .position(|&u| u)
                        .unwrap_or(0);
                    let other = palette.get(other_pi).copied().unwrap_or(default_state);
                    let mut new_data = vec![0_u64; words_for_bits(4)].into_boxed_slice();
                    write_packed(&mut new_data, 4, idx, 1);
                    *self = Self::Indirect {
                        palette: vec![other, state],
                        bits_per_entry: 4,
                        data: new_data,
                        non_default: *non_default,
                    };
                    return prev;
                }
                if used_count < palette.len() {
                    let mut remap = [0_u8; 256];
                    let mut new_palette = Vec::with_capacity(used_count + 1);
                    for (old_idx, &entry) in palette.iter().enumerate() {
                        if used.get(old_idx).copied().unwrap_or(false) {
                            remap[old_idx] = new_palette.len() as u8;
                            new_palette.push(entry);
                        }
                    }
                    let new_state_pi = new_palette.len();
                    new_palette.push(state);
                    let new_bits = bits_for_palette_len(new_palette.len());
                    let mut new_data = vec![0_u64; words_for_bits(new_bits)].into_boxed_slice();
                    for cell in 0..SECTION_CELLS {
                        let out_pi = if cell == idx {
                            new_state_pi
                        } else {
                            let old_cell_pi = read_packed(data, *bits_per_entry, cell);
                            usize::from(remap.get(old_cell_pi).copied().unwrap_or(0))
                        };
                        write_packed(&mut new_data, new_bits, cell, out_pi);
                    }
                    *self = Self::Indirect {
                        palette: new_palette,
                        bits_per_entry: new_bits,
                        data: new_data,
                        non_default: *non_default,
                    };
                    return prev;
                }
                if *bits_per_entry < 8 {
                    let new_bits = *bits_per_entry + 1;
                    let mut new_data = vec![0_u64; words_for_bits(new_bits)].into_boxed_slice();
                    for cell in 0..SECTION_CELLS {
                        let pi = read_packed(data, *bits_per_entry, cell);
                        write_packed(&mut new_data, new_bits, cell, pi);
                    }
                    let new_pi = palette.len();
                    palette.push(state);
                    write_packed(&mut new_data, new_bits, idx, new_pi);
                    *bits_per_entry = new_bits;
                    *data = new_data;
                    return prev;
                }
                // > 256 unique states in this section: promote to Direct.
                let mut direct = new_direct_buffer(default_state);
                for (cell, slot) in direct.iter_mut().enumerate() {
                    if cell == idx {
                        *slot = state;
                    } else {
                        let pi = read_packed(data, 8, cell);
                        *slot = palette.get(pi).copied().unwrap_or(default_state);
                    }
                }
                *self = Self::Direct {
                    data: direct,
                    non_default: *non_default,
                };
                prev
            }
            Self::Direct { data, non_default } => {
                let Some(slot) = data.get_mut(idx) else {
                    return default_state;
                };
                let prev = *slot;
                if prev == state {
                    return prev;
                }
                if prev == default_state {
                    *non_default += 1;
                } else if state == default_state {
                    *non_default -= 1;
                }
                if *non_default == 0 {
                    *self = Self::SingleValue(default_state);
                    return prev;
                }
                *slot = state;
                prev
            }
        }
    }

    fn collapse_if_uniform(&mut self) {
        match self {
            Self::SingleValue(_) => {}
            Self::Indirect {
                palette,
                bits_per_entry,
                data,
                non_default,
            } => {
                if *non_default != SECTION_CELLS as u16 {
                    return;
                }
                let first_pi = read_packed(data, *bits_per_entry, 0);
                let first_state = palette.get(first_pi).copied().unwrap_or(BlockState(0));
                for cell in 1..SECTION_CELLS {
                    let pi = read_packed(data, *bits_per_entry, cell);
                    if palette.get(pi).copied() != Some(first_state) {
                        return;
                    }
                }
                *self = Self::SingleValue(first_state);
            }
            Self::Direct { data, non_default } => {
                if *non_default != SECTION_CELLS as u16 {
                    return;
                }
                let first = data[0];
                if data.iter().all(|&s| s == first) {
                    *self = Self::SingleValue(first);
                }
            }
        }
    }

    fn count_matching(
        &self,
        default_state: BlockState,
        predicate: &impl Fn(BlockState) -> bool,
    ) -> usize {
        match self {
            Self::SingleValue(state) => {
                if *state != default_state && predicate(*state) {
                    SECTION_CELLS
                } else {
                    0
                }
            }
            Self::Indirect {
                palette,
                bits_per_entry,
                data,
                non_default,
            } => {
                if *non_default == 0 {
                    return 0;
                }
                let mut matches = [false; 256];
                let mut any_match = false;
                let mut all_non_default_match = true;
                for (pi, &state) in palette.iter().enumerate() {
                    if state != default_state {
                        let matched = predicate(state);
                        if let Some(slot) = matches.get_mut(pi) {
                            *slot = matched;
                        }
                        if matched {
                            any_match = true;
                        } else {
                            all_non_default_match = false;
                        }
                    }
                }
                if !any_match {
                    return 0;
                }
                if all_non_default_match {
                    return usize::from(*non_default);
                }
                let bits = usize::from(*bits_per_entry);
                let lanes = 64 / bits;
                let mask = (1_u64 << bits) - 1;
                let mut count = 0_usize;
                let mut remaining = SECTION_CELLS;
                for &word in data.iter() {
                    let take = remaining.min(lanes);
                    let mut w = word;
                    for _ in 0..take {
                        let pi = (w & mask) as usize;
                        w >>= bits;
                        if matches.get(pi).copied().unwrap_or(false) {
                            count += 1;
                        }
                    }
                    remaining -= take;
                }
                count
            }
            Self::Direct { data, non_default } => {
                if *non_default == 0 {
                    return 0;
                }
                data.iter()
                    .filter(|&&state| state != default_state && predicate(state))
                    .count()
            }
        }
    }
}

#[derive(Debug, Clone)]
struct ChunkData {
    sections: Vec<Arc<PalettedSection>>,
    extra: Option<Arc<BTreeMap<LocalBlockPos, BlockState>>>,
    entry_count: usize,
}

#[inline]
fn section_cell_index(x: u8, local_y: usize, z: u8) -> usize {
    (local_y << 8) | (usize::from(z) << 4) | usize::from(x)
}

fn collect_sorted_entries(
    chunk: &ChunkData,
    geometry: DimensionGeometry,
    default_state: BlockState,
    out: &mut Vec<(LocalBlockPos, BlockState)>,
) {
    if chunk.entry_count == 0 {
        return;
    }
    let extra = chunk.extra.as_deref();
    let min_y = geometry.min_y;
    let max_y = geometry.max_y();
    let mut active_mask = 0_u32;
    for (sec_idx, sec) in chunk.sections.iter().enumerate() {
        if sec.non_default(default_state) != 0 && sec_idx < 32 {
            active_mask |= 1_u32 << sec_idx;
        }
    }
    for x in 0..16_u8 {
        if let Some(extra_map) = extra {
            let start = LocalBlockPos {
                x,
                y: i32::MIN,
                z: 0,
            };
            let mid = LocalBlockPos { x, y: min_y, z: 0 };
            for (&pos, &state) in extra_map.range(start..mid) {
                out.push((pos, state));
            }
        }
        let x_usize = usize::from(x);
        for (sec_idx, sec) in chunk.sections.iter().enumerate() {
            if sec_idx < 32 && (active_mask & (1_u32 << sec_idx)) == 0 {
                continue;
            }
            let base_y = min_y + (sec_idx as i32) * SECTION_HEIGHT;
            match sec.as_ref() {
                PalettedSection::SingleValue(state) => {
                    let state = *state;
                    if state != default_state {
                        for ly in 0..16_i32 {
                            let y = base_y + ly;
                            for z in 0..16_u8 {
                                out.push((LocalBlockPos { x, y, z }, state));
                            }
                        }
                    }
                }
                PalettedSection::Indirect {
                    palette,
                    bits_per_entry,
                    data,
                    ..
                } => {
                    let bits = usize::from(*bits_per_entry);
                    let lanes = 64 / bits;
                    let mask = (1_u64 << bits) - 1;
                    for ly in 0..16_usize {
                        let y = base_y + ly as i32;
                        let y_base = ly << 8;
                        for z in 0..16_usize {
                            let idx = y_base | (z << 4) | x_usize;
                            let word = data.get(idx / lanes).copied().unwrap_or(0);
                            let pi = ((word >> ((idx % lanes) * bits)) & mask) as usize;
                            let state = palette.get(pi).copied().unwrap_or(default_state);
                            if state != default_state {
                                out.push((LocalBlockPos { x, y, z: z as u8 }, state));
                            }
                        }
                    }
                }
                PalettedSection::Direct { data, .. } => {
                    for ly in 0..16_usize {
                        let y = base_y + ly as i32;
                        let y_base = ly << 8;
                        for z in 0..16_usize {
                            let idx = y_base | (z << 4) | x_usize;
                            let state = data[idx];
                            if state != default_state {
                                out.push((LocalBlockPos { x, y, z: z as u8 }, state));
                            }
                        }
                    }
                }
            }
        }
        if let Some(extra_map) = extra {
            let mid_end = LocalBlockPos { x, y: max_y, z: 0 };
            let end = LocalBlockPos {
                x,
                y: i32::MAX,
                z: u8::MAX,
            };
            for (&pos, &state) in extra_map.range(mid_end..=end) {
                out.push((pos, state));
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChunkStore {
    geometry: DimensionGeometry,
    default_state: BlockState,
    max_chunks: usize,
    max_entries_per_chunk: usize,
    empty_section: Arc<PalettedSection>,
    empty_chunk: Arc<ChunkData>,
    chunks: BTreeMap<ChunkPos, Arc<ChunkData>>,
}

impl ChunkStore {
    /// Limits include empty loaded chunks and non-default entries respectively.
    /// Zero limits are valid. Loading and writing never perform disk I/O.
    /// Defaults to Overworld vertical geometry (`min_y = -64, height = 384, 24 sections`).
    pub fn new(default_state: BlockState, max_chunks: usize, max_entries_per_chunk: usize) -> Self {
        Self::new_with_geometry(
            DimensionGeometry::OVERWORLD,
            default_state,
            max_chunks,
            max_entries_per_chunk,
        )
    }

    pub fn new_with_geometry(
        geometry: DimensionGeometry,
        default_state: BlockState,
        max_chunks: usize,
        max_entries_per_chunk: usize,
    ) -> Self {
        let empty_section = Arc::new(PalettedSection::SingleValue(default_state));
        let empty_chunk = Arc::new(ChunkData {
            sections: vec![Arc::clone(&empty_section); geometry.section_count],
            extra: None,
            entry_count: 0,
        });
        Self {
            geometry,
            default_state,
            max_chunks,
            max_entries_per_chunk,
            empty_section,
            empty_chunk,
            chunks: BTreeMap::new(),
        }
    }

    #[inline]
    pub fn geometry(&self) -> DimensionGeometry {
        self.geometry
    }

    pub fn default_state(&self) -> BlockState {
        self.default_state
    }

    pub fn loaded_chunks(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_loaded(&self, position: ChunkPos) -> bool {
        self.chunks.contains_key(&position)
    }

    /// Explicitly load an empty chunk. Returns false if already loaded.
    /// Existing contents survive repeated loads, even when capacity is full.
    pub fn load_chunk(&mut self, position: ChunkPos) -> Result<bool, WorldError> {
        if self.is_loaded(position) {
            return Ok(false);
        }
        if self.chunks.len() >= self.max_chunks {
            return Err(WorldError::Capacity);
        }
        self.chunks.insert(position, Arc::clone(&self.empty_chunk));
        Ok(true)
    }

    /// Explicitly discard a loaded chunk and its contents; returns whether present.
    pub fn unload_chunk(&mut self, position: ChunkPos) -> bool {
        self.chunks.remove(&position).is_some()
    }

    /// Zero-allocation borrow of one 16x16x16 section inside `0..geometry.section_count`.
    pub fn chunk_section(
        &self,
        position: ChunkPos,
        section_index: usize,
    ) -> Option<ChunkSectionView<'_>> {
        let chunk = self.chunks.get(&position)?;
        chunk.sections.get(section_index).map(|sec| sec.as_view())
    }

    /// Zero-allocation borrow of all 24 standard Overworld sections (`y = -64..320`).
    /// Returns `None` if chunk is not loaded or `geometry.section_count != CHUNK_SECTION_COUNT`.
    pub fn chunk_sections(
        &self,
        position: ChunkPos,
    ) -> Option<[ChunkSectionView<'_>; CHUNK_SECTION_COUNT]> {
        if self.geometry.section_count != CHUNK_SECTION_COUNT {
            return None;
        }
        let chunk = self.chunks.get(&position)?;
        if chunk.sections.len() != CHUNK_SECTION_COUNT {
            return None;
        }
        Some(core::array::from_fn(|idx| chunk.sections[idx].as_view()))
    }

    /// Borrow all sections for any dimension geometry (`16` or `24` sections).
    pub fn chunk_section_views(&self, position: ChunkPos) -> Option<Vec<ChunkSectionView<'_>>> {
        let chunk = self.chunks.get(&position)?;
        Some(chunk.sections.iter().map(|sec| sec.as_view()).collect())
    }

    /// Returns whether the loaded chunk contains any non-default entries outside `geometry`.
    pub fn chunk_has_extra_entries(&self, position: ChunkPos) -> Option<bool> {
        let chunk = self.chunks.get(&position)?;
        Some(chunk.extra.as_ref().is_some_and(|extra| !extra.is_empty()))
    }

    pub fn snapshot_chunk(&self, position: ChunkPos) -> Option<ChunkSnapshot> {
        self.chunks.get(&position).map(|chunk| {
            let mut entries = Vec::with_capacity(chunk.entry_count);
            collect_sorted_entries(chunk, self.geometry, self.default_state, &mut entries);
            ChunkSnapshot {
                position,
                default_state: self.default_state,
                entries,
            }
        })
    }

    pub fn entry_count(&self, position: ChunkPos) -> Option<usize> {
        self.chunks.get(&position).map(|chunk| chunk.entry_count)
    }

    /// Exact resident heap byte footprint of all loaded chunks, paletted sections,
    /// sparse out-of-range entries, and `Arc`/map container overhead.
    pub fn resident_memory_bytes(&self) -> usize {
        const BTREE_ENTRY_OVERHEAD: usize = 8;
        const ARC_HEADER_BYTES: usize = 2 * core::mem::size_of::<usize>();

        let mut total = ARC_HEADER_BYTES
            + core::mem::size_of::<PalettedSection>()
            + ARC_HEADER_BYTES
            + core::mem::size_of::<ChunkData>()
            + self.empty_chunk.sections.capacity() * core::mem::size_of::<Arc<PalettedSection>>();

        if self.chunks.is_empty() {
            return total;
        }
        total += self.chunks.len()
            * (core::mem::size_of::<ChunkPos>()
                + core::mem::size_of::<Arc<ChunkData>>()
                + BTREE_ENTRY_OVERHEAD);

        for chunk_arc in self.chunks.values() {
            if Arc::ptr_eq(chunk_arc, &self.empty_chunk) {
                continue;
            }
            total += ARC_HEADER_BYTES
                + core::mem::size_of::<ChunkData>()
                + chunk_arc.sections.capacity() * core::mem::size_of::<Arc<PalettedSection>>();
            for sec_arc in &chunk_arc.sections {
                if Arc::ptr_eq(sec_arc, &self.empty_section) {
                    continue;
                }
                total += ARC_HEADER_BYTES + core::mem::size_of::<PalettedSection>();
                match sec_arc.as_ref() {
                    PalettedSection::SingleValue(_) => {}
                    PalettedSection::Indirect { palette, data, .. } => {
                        total += palette.capacity() * core::mem::size_of::<BlockState>();
                        total += data.len() * core::mem::size_of::<u64>();
                    }
                    PalettedSection::Direct { .. } => {
                        total += SECTION_CELLS * core::mem::size_of::<BlockState>();
                    }
                }
            }
            if let Some(extra) = &chunk_arc.extra {
                total += ARC_HEADER_BYTES
                    + core::mem::size_of::<BTreeMap<LocalBlockPos, BlockState>>()
                    + extra.len()
                        * (core::mem::size_of::<LocalBlockPos>()
                            + core::mem::size_of::<BlockState>()
                            + BTREE_ENTRY_OVERHEAD);
            }
        }
        total
    }

    /// Count matching explicit entries without copying or enumerating implicit
    /// default cells. The complete loaded-entry shape is bounded before scanning.
    pub fn count_state_entries(
        &self,
        position: ChunkPos,
        state: BlockState,
        maximum_entries: usize,
    ) -> Result<usize, SnapshotCaptureError> {
        self.count_entries_matching(position, maximum_entries, |value| value == state)
    }

    /// Count explicit non-default entries in a single pass matching `predicate`
    /// without copying or enumerating implicit default cells.
    pub fn count_entries_matching(
        &self,
        position: ChunkPos,
        maximum_entries: usize,
        predicate: impl Fn(BlockState) -> bool,
    ) -> Result<usize, SnapshotCaptureError> {
        let chunk = self
            .chunks
            .get(&position)
            .ok_or(SnapshotCaptureError::Unavailable)?;
        if chunk.entry_count > maximum_entries {
            return Err(SnapshotCaptureError::Capacity);
        }
        let mut total = 0_usize;
        for sec in &chunk.sections {
            total += sec.count_matching(self.default_state, &predicate);
        }
        if let Some(extra) = &chunk.extra {
            total += extra.values().filter(|&&value| predicate(value)).count();
        }
        Ok(total)
    }

    /// Count before fallible Vec reservation, then copy exact sorted entries.
    /// No mutation or I/O; BTree allocations are not involved in this capture.
    pub fn try_snapshot_chunk(
        &self,
        position: ChunkPos,
        maximum_entries: usize,
    ) -> Result<ChunkSnapshot, SnapshotCaptureError> {
        let chunk = self
            .chunks
            .get(&position)
            .ok_or(SnapshotCaptureError::Unavailable)?;
        if chunk.entry_count > maximum_entries {
            return Err(SnapshotCaptureError::Capacity);
        }
        let mut copied = Vec::new();
        copied
            .try_reserve_exact(chunk.entry_count)
            .map_err(|_| SnapshotCaptureError::AllocationCapacity)?;
        collect_sorted_entries(chunk, self.geometry, self.default_state, &mut copied);
        Ok(ChunkSnapshot {
            position,
            default_state: self.default_state,
            entries: copied,
        })
    }

    /// Private path for a fresh, air-default, single-column worker store.
    /// The generator emits one state per cell, with no redundant coordinates
    /// or out-of-height entries. Validate the shape before indexing any band.
    fn stage_terrain(
        &mut self,
        position: ChunkPos,
        blocks: &[VanillaBlockState],
    ) -> Result<(), SnapshotError> {
        let height = usize::from(self.geometry.height);
        if self.default_state != BlockState(0)
            || self.max_chunks != 1
            || !self.chunks.is_empty()
            || height == 0
            || !height.is_multiple_of(16)
            || height / 16 != self.geometry.section_count
            || blocks.len() != height * 256
        {
            return Err(SnapshotError::World(WorldError::Capacity));
        }
        let mut sections = Vec::with_capacity(self.geometry.section_count);
        let mut entry_count = 0;
        for base in (0..height).step_by(16) {
            let section = PalettedSection::from_terrain(blocks, height, base);
            let count = section.non_default(self.default_state);
            entry_count += usize::from(count);
            if entry_count > self.max_entries_per_chunk {
                return Err(SnapshotError::World(WorldError::Capacity));
            }
            if count == 0 {
                sections.push(Arc::clone(&self.empty_section));
            } else {
                sections.push(Arc::new(section));
            }
        }
        self.chunks.insert(
            position,
            Arc::new(ChunkData {
                sections,
                extra: None,
                entry_count,
            }),
        );
        Ok(())
    }

    /// Move a validated column from a single-chunk staging store. Recheck
    /// the destination's geometry and limits, which may differ at delivery.
    fn adopt_staged_chunk(&mut self, mut source: Self, position: ChunkPos) -> bool {
        if source.geometry != self.geometry
            || source.default_state != self.default_state
            || source.loaded_chunks() != 1
            || (!self.is_loaded(position) && self.loaded_chunks() >= self.max_chunks)
        {
            return false;
        }
        let Some(chunk) = source.chunks.remove(&position) else {
            return false;
        };
        if chunk.entry_count > self.max_entries_per_chunk {
            return false;
        }
        self.chunks.insert(position, chunk);
        true
    }

    /// Validate and atomically replace or load one chunk from an owned snapshot.
    /// Input entries may be unordered, but must be unique and non-default.
    /// All returned errors leave the store unchanged. This performs no disk I/O.
    pub fn restore_chunk(&mut self, snapshot: &ChunkSnapshot) -> Result<(), SnapshotError> {
        // Bound staging allocation independently of the caller-owned input size.
        if snapshot.entries.len() > self.max_entries_per_chunk {
            return Err(SnapshotError::World(WorldError::Capacity));
        }
        if snapshot.default_state != self.default_state {
            return Err(SnapshotError::DefaultStateMismatch {
                expected: self.default_state,
                actual: snapshot.default_state,
            });
        }
        if !self.is_loaded(snapshot.position) && self.chunks.len() >= self.max_chunks {
            return Err(SnapshotError::World(WorldError::Capacity));
        }
        if snapshot.entries.is_empty() {
            self.chunks
                .insert(snapshot.position, Arc::clone(&self.empty_chunk));
            return Ok(());
        }
        let is_sorted = snapshot.entries.windows(2).all(|w| w[0].0 < w[1].0);
        let mut sections =
            vec![PalettedSection::SingleValue(self.default_state); self.geometry.section_count];
        let mut extra: Option<BTreeMap<LocalBlockPos, BlockState>> = None;

        for &(position, state) in &snapshot.entries {
            if i32::from(position.x) >= CHUNK_WIDTH || i32::from(position.z) >= CHUNK_WIDTH {
                return Err(SnapshotError::InvalidLocalCoordinate { position });
            }
            if state == self.default_state {
                return Err(SnapshotError::RedundantDefaultEntry { position });
            }
            if let Some((sec_idx, ly)) = self.geometry.section_coords(position.y) {
                let cell_idx = section_cell_index(position.x, ly, position.z);
                let section = &mut sections[sec_idx];
                if is_sorted {
                    section.insert_fresh(cell_idx, state, self.default_state);
                } else if section.set(cell_idx, state, self.default_state) != self.default_state {
                    return Err(SnapshotError::DuplicateEntry { position });
                }
            } else {
                let extra_map = extra.get_or_insert_with(BTreeMap::new);
                if extra_map.insert(position, state).is_some() {
                    return Err(SnapshotError::DuplicateEntry { position });
                }
            }
        }

        for section in &mut sections {
            section.collapse_if_uniform();
        }
        let mut arc_sections = Vec::with_capacity(sections.len());
        for section in sections {
            if section == PalettedSection::SingleValue(self.default_state) {
                arc_sections.push(Arc::clone(&self.empty_section));
            } else {
                arc_sections.push(Arc::new(section));
            }
        }
        // The live store is touched only after validation of the entire snapshot.
        self.chunks.insert(
            snapshot.position,
            Arc::new(ChunkData {
                sections: arc_sections,
                extra: extra.map(Arc::new),
                entry_count: snapshot.entries.len(),
            }),
        );
        Ok(())
    }
}

impl BlockWorld for ChunkStore {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        let chunk = self
            .chunks
            .get(&chunk_position(position))
            .ok_or(WorldError::Unavailable)?;
        let local = local_position(position);
        if let Some((sec_idx, ly)) = self.geometry.section_coords(local.y) {
            let cell_idx = section_cell_index(local.x, ly, local.z);
            Ok(chunk.sections[sec_idx].get(cell_idx, self.default_state))
        } else {
            Ok(chunk
                .extra
                .as_ref()
                .and_then(|extra| extra.get(&local).copied())
                .unwrap_or(self.default_state))
        }
    }

    fn set_block(
        &mut self,
        position: BlockPos,
        state: BlockState,
    ) -> Result<BlockState, WorldError> {
        let chunk_pos = chunk_position(position);
        let chunk = self.chunks.get(&chunk_pos).ok_or(WorldError::Unavailable)?;
        let local = local_position(position);
        let previous = if let Some((sec_idx, ly)) = self.geometry.section_coords(local.y) {
            let cell_idx = section_cell_index(local.x, ly, local.z);
            chunk.sections[sec_idx].get(cell_idx, self.default_state)
        } else {
            chunk
                .extra
                .as_ref()
                .and_then(|extra| extra.get(&local).copied())
                .unwrap_or(self.default_state)
        };
        if previous == state {
            return Ok(previous);
        }
        // Updating a present entry consumes no additional capacity.
        // Check before mutation so policy failures preserve all contents.
        if previous == self.default_state && chunk.entry_count >= self.max_entries_per_chunk {
            return Err(WorldError::Capacity);
        }
        let Some(chunk_arc) = self.chunks.get_mut(&chunk_pos) else {
            return Err(WorldError::Unavailable);
        };
        let chunk_mut = Arc::make_mut(chunk_arc);
        if let Some((sec_idx, ly)) = self.geometry.section_coords(local.y) {
            let cell_idx = section_cell_index(local.x, ly, local.z);
            let section_mut = Arc::make_mut(&mut chunk_mut.sections[sec_idx]);
            section_mut.set(cell_idx, state, self.default_state);
            if section_mut.non_default(self.default_state) == SECTION_CELLS as u16 {
                section_mut.collapse_if_uniform();
            }
            if *section_mut == PalettedSection::SingleValue(self.default_state) {
                chunk_mut.sections[sec_idx] = Arc::clone(&self.empty_section);
            }
        } else if state == self.default_state {
            if let Some(extra_arc) = chunk_mut.extra.as_mut() {
                let extra_mut = Arc::make_mut(extra_arc);
                extra_mut.remove(&local);
                if extra_mut.is_empty() {
                    chunk_mut.extra = None;
                }
            }
        } else {
            let extra_arc = chunk_mut
                .extra
                .get_or_insert_with(|| Arc::new(BTreeMap::new()));
            Arc::make_mut(extra_arc).insert(local, state);
        }
        if previous == self.default_state {
            chunk_mut.entry_count += 1;
        } else if state == self.default_state {
            chunk_mut.entry_count -= 1;
        }
        Ok(previous)
    }
}

#[cfg(test)]
mod restore_chunk_tests {
    use super::*;

    #[test]
    #[ignore = "palette timing comparison"]
    fn compare_mixed_palettes() -> Result<(), crate::vanilla_generator::GeneratorError> {
        use crate::vanilla_generator::VanillaChunkGenerator;
        use ironleaf_model::DimensionId;
        use std::hint::black_box;
        for (seed, x, z) in [(0, 403, -305), (1, -4, -3)] {
            let mut g = VanillaChunkGenerator::new(DimensionId::Overworld, seed)?;
            let mut set = Vec::new();
            for i in 0..48 {
                let p = ChunkPos {
                    x: x + i % 8,
                    z: z + i / 8,
                };
                let data = g.generate_streamed_chunk(p, None)?.blocks_y_fast;
                let mut levels = Vec::new();
                for base in (0..384).step_by(16) {
                    if matches!(
                        PalettedSection::from_terrain(&data, 384, base),
                        PalettedSection::SingleValue(_)
                    ) {
                        continue;
                    }
                    assert_eq!(
                        PalettedSection::four_bit_terrain(&data, 384, base),
                        PalettedSection::scalar_terrain(&data, 384, base)
                    );
                    levels.push(base);
                }
                set.push((data, levels));
            }
            for fast in [false, true, true, false] {
                let start = std::time::Instant::now();
                for _ in 0..32 {
                    for (data, levels) in &set {
                        for &base in levels {
                            if fast {
                                black_box(PalettedSection::four_bit_terrain(data, 384, base));
                            } else {
                                black_box(PalettedSection::scalar_terrain(data, 384, base));
                            }
                        }
                    }
                }
                eprintln!("palette trial {seed} {fast} {:?}", start.elapsed());
            }
        }
        Ok(())
    }

    #[test]
    fn packed_nibbles_read_each_lane_and_preserve_short_input_fallback() {
        let mut data = [0; 256];
        for i in 0..SECTION_CELLS {
            write_packed(&mut data, 4, i, (i * 5 + i / 16) & 15);
        }
        for i in 0..SECTION_CELLS {
            assert_eq!(read_packed(&data, 4, i), (i * 5 + i / 16) & 15);
        }
        assert_eq!(read_packed(&data[..255], 4, SECTION_CELLS - 1), 0);
    }

    #[test]
    fn fresh_terrain_palette_preserves_nibbles_and_collisions() {
        for count in [2, 15, 16, 17, 255, 257] {
            let mut blocks = vec![VanillaBlockState(0); 256 * 32];
            let mut expected = PalettedSection::SingleValue(BlockState(0));
            for x in 0..16 {
                for y in 0..16 {
                    for z in 0..16 {
                        let i = (y << 8) | (z << 4) | x;
                        let id = ((i % count) as u32) * 64;
                        blocks[(z * 16 + x) * 32 + y + 16] = VanillaBlockState(id);
                        expected.set(i, BlockState(id), BlockState(0));
                    }
                }
            }
            assert_eq!(PalettedSection::from_terrain(&blocks, 32, 16), expected);
        }
    }

    #[test]
    fn fresh_section_matches_normal_writes_across_palette_transitions() {
        let empty = BlockState(17);
        for kinds in [1, 15, 16, 255, 256] {
            let mut bulk = PalettedSection::SingleValue(empty);
            let mut normal = bulk.clone();
            for i in 0..SECTION_CELLS {
                let idx = (i * 257) % SECTION_CELLS;
                let state = BlockState(18 + (i % kinds) as u32);
                bulk.insert_fresh(idx, state, empty);
                normal.set(idx, state, empty);
            }
            assert_eq!(bulk, normal);
        }
    }

    #[test]
    fn sorted_bulk_and_unsorted_restore_match_reads_and_error_precedence() {
        let air = BlockState(0);
        let stone = BlockState(1);
        let dirt = BlockState(2);
        let pos = ChunkPos { x: 0, z: 0 };
        let sorted_entries = vec![
            (LocalBlockPos { x: 0, y: 1, z: 0 }, stone),
            (LocalBlockPos { x: 1, y: 5, z: 2 }, dirt),
            (
                LocalBlockPos {
                    x: 15,
                    y: 64,
                    z: 15,
                },
                stone,
            ),
        ];
        let unsorted_entries = vec![
            (
                LocalBlockPos {
                    x: 15,
                    y: 64,
                    z: 15,
                },
                stone,
            ),
            (LocalBlockPos { x: 0, y: 1, z: 0 }, stone),
            (LocalBlockPos { x: 1, y: 5, z: 2 }, dirt),
        ];
        let mut s1 = ChunkStore::new(air, 1, 8);
        let mut s2 = ChunkStore::new(air, 1, 8);
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: sorted_entries,
            }),
            Ok(())
        );
        assert_eq!(
            s2.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: unsorted_entries,
            }),
            Ok(())
        );
        assert_eq!(s1.snapshot_chunk(pos), s2.snapshot_chunk(pos));

        let bad_coord = LocalBlockPos { x: 16, y: 1, z: 0 };
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![(bad_coord, air)],
            }),
            Err(SnapshotError::InvalidLocalCoordinate {
                position: bad_coord
            })
        );
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![(LocalBlockPos { x: 2, y: 1, z: 0 }, air)],
            }),
            Err(SnapshotError::RedundantDefaultEntry {
                position: LocalBlockPos { x: 2, y: 1, z: 0 }
            })
        );
        let dup = LocalBlockPos { x: 3, y: 1, z: 0 };
        assert_eq!(
            s1.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![(dup, stone), (dup, dirt)],
            }),
            Err(SnapshotError::DuplicateEntry { position: dup })
        );
        let mut small = ChunkStore::new(air, 1, 1);
        assert_eq!(
            small.restore_chunk(&ChunkSnapshot {
                position: pos,
                default_state: air,
                entries: vec![
                    (LocalBlockPos { x: 0, y: 1, z: 0 }, stone),
                    (LocalBlockPos { x: 0, y: 2, z: 0 }, stone),
                ],
            }),
            Err(SnapshotError::World(WorldError::Capacity))
        );
    }

    #[test]
    fn paletted_sections_upgrade_compact_promote_and_collapse_cleanly() -> Result<(), WorldError> {
        let air = BlockState(0);
        let pos = ChunkPos { x: -1, z: 2 };
        let mut store = ChunkStore::new(air, 2, 10_000);
        store.load_chunk(pos)?;
        assert_eq!(store.chunk_has_extra_entries(pos), Some(false));
        assert!(matches!(
            store.chunk_section(pos, 0),
            Some(ChunkSectionView::SingleValue(s)) if s == air
        ));

        // Fill 300 distinct states into section 0 (y = -64..-48) to exercise
        // 4->5->6->7->8 bit Indirect growth and >256 Direct promotion.
        let mut idx = 0_i32;
        for ly in 0..2 {
            for z in 0..16 {
                for x in 0..16 {
                    if idx >= 300 {
                        break;
                    }
                    let world_pos = BlockPos {
                        x: pos.x * 16 + x,
                        y: -64 + ly,
                        z: pos.z * 16 + z,
                    };
                    let state = BlockState((idx + 1) as u32);
                    assert_eq!(store.set_block(world_pos, state), Ok(air));
                    idx += 1;
                }
            }
        }
        assert_eq!(store.entry_count(pos), Some(300));
        assert!(store.resident_memory_bytes() >= 16_384);
        assert!(matches!(
            store.chunk_section(pos, 0),
            Some(ChunkSectionView::Direct {
                non_default: 300,
                ..
            })
        ));
        assert!(matches!(
            store.chunk_section(pos, 1),
            Some(ChunkSectionView::SingleValue(s)) if s == air
        ));

        // CoW clone must be O(1) and completely independent on write.
        let cloned = store.clone();
        let edit_pos = BlockPos {
            x: pos.x * 16,
            y: -64,
            z: pos.z * 16,
        };
        assert_eq!(
            store.set_block(edit_pos, BlockState(9999)),
            Ok(BlockState(1))
        );
        assert_eq!(cloned.block(edit_pos), Ok(BlockState(1)));
        assert_eq!(store.block(edit_pos), Ok(BlockState(9999)));

        // Clearing all 300 blocks in `store` collapses Direct back to SingleValue(air).
        store.set_block(edit_pos, air)?;
        for i in 1..300 {
            let x = i % 16;
            let z = (i / 16) % 16;
            let ly = i / 256;
            let world_pos = BlockPos {
                x: pos.x * 16 + x,
                y: -64 + ly,
                z: pos.z * 16 + z,
            };
            store.set_block(world_pos, air)?;
        }
        assert_eq!(store.entry_count(pos), Some(0));
        assert!(matches!(
            store.chunk_section(pos, 0),
            Some(ChunkSectionView::SingleValue(s)) if s == air
        ));

        // Cloned store retains all 300 entries and matches snapshot/count invariants.
        let snap = cloned
            .try_snapshot_chunk(pos, 10_000)
            .map_err(|_| WorldError::Capacity)?;
        assert_eq!(snap.entries.len(), 300);
        assert!(snap.entries.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(
            cloned.count_entries_matching(pos, 10_000, |s| s.0 <= 10),
            Ok(10)
        );
        Ok(())
    }

    #[test]
    fn indirect_palette_compacts_unused_entries_before_growing_bits() -> Result<(), WorldError> {
        let air = BlockState(0);
        let pos = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new(air, 1, 100);
        store.load_chunk(pos)?;
        // Set 15 distinct states (plus air = 16 -> 4 bits), then replace state(1) with air
        // so state(1) is unused, then set state(16) -> should stay 4 bits instead of growing to 5!
        for i in 1..=15_u32 {
            store.set_block(
                BlockPos {
                    x: i as i32,
                    y: 0,
                    z: 0,
                },
                BlockState(i),
            )?;
        }
        store.set_block(BlockPos { x: 1, y: 0, z: 0 }, air)?;
        store.set_block(BlockPos { x: 1, y: 0, z: 1 }, BlockState(16))?;
        assert!(matches!(
            store.chunk_section(pos, 4),
            Some(ChunkSectionView::Indirect {
                bits_per_entry: 4,
                non_default: 15,
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn mixed_section_and_out_of_range_y_preserve_exact_ord_snapshot_order()
    -> Result<(), SnapshotError> {
        let air = BlockState(0);
        let stone = BlockState(1);
        let dirt = BlockState(2);
        let pos = ChunkPos { x: 3, z: -4 };
        let mut entries = vec![
            (
                LocalBlockPos {
                    x: 0,
                    y: i32::MIN,
                    z: 15,
                },
                stone,
            ),
            (LocalBlockPos { x: 0, y: -65, z: 0 }, dirt),
            (LocalBlockPos { x: 0, y: -64, z: 0 }, stone),
            (LocalBlockPos { x: 0, y: 0, z: 1 }, dirt),
            (
                LocalBlockPos {
                    x: 0,
                    y: 319,
                    z: 15,
                },
                stone,
            ),
            (LocalBlockPos { x: 0, y: 320, z: 0 }, dirt),
            (
                LocalBlockPos {
                    x: 0,
                    y: i32::MAX,
                    z: 15,
                },
                stone,
            ),
            (
                LocalBlockPos {
                    x: 15,
                    y: -100,
                    z: 2,
                },
                dirt,
            ),
            (LocalBlockPos { x: 15, y: 42, z: 7 }, stone),
            (
                LocalBlockPos {
                    x: 15,
                    y: 500,
                    z: 9,
                },
                dirt,
            ),
        ];
        // Reverse input so unsorted path is exercised as well.
        entries.reverse();
        let mut store = ChunkStore::new(air, 1, 64);
        store.restore_chunk(&ChunkSnapshot {
            position: pos,
            default_state: air,
            entries: entries.clone(),
        })?;
        assert_eq!(store.chunk_has_extra_entries(pos), Some(true));
        assert_eq!(store.entry_count(pos), Some(entries.len()));

        entries.sort_by_key(|(p, _)| *p);
        let snapped = store
            .try_snapshot_chunk(pos, 64)
            .map_err(|_| SnapshotError::World(WorldError::Capacity))?;
        assert_eq!(snapped.entries, entries);
        assert_eq!(store.snapshot_chunk(pos), Some(snapped));
        Ok(())
    }

    #[test]
    fn nether_and_end_16_section_chunk_store_geometry() -> Result<(), WorldError> {
        let air = BlockState(0);
        let netherrack = BlockState(87);
        let pos = ChunkPos { x: 0, z: 0 };
        let mut store = ChunkStore::new_with_geometry(DimensionGeometry::NETHER, air, 2, 10_000);
        assert_eq!(store.geometry(), DimensionGeometry::NETHER);
        assert_eq!(store.geometry().section_count, 16);
        store.load_chunk(pos)?;
        assert!(store.chunk_sections(pos).is_none());
        assert_eq!(store.chunk_section_views(pos).map(|v| v.len()), Some(16));

        store.set_block(BlockPos { x: 3, y: 0, z: 4 }, netherrack)?;
        store.set_block(BlockPos { x: 5, y: 255, z: 6 }, netherrack)?;
        // Out of 0..256 goes to extra without error.
        store.set_block(BlockPos { x: 1, y: -10, z: 1 }, netherrack)?;
        assert_eq!(store.chunk_has_extra_entries(pos), Some(true));
        assert_eq!(store.entry_count(pos), Some(3));
        assert_eq!(store.block(BlockPos { x: 3, y: 0, z: 4 }), Ok(netherrack));
        assert_eq!(store.block(BlockPos { x: 5, y: 255, z: 6 }), Ok(netherrack));
        Ok(())
    }
}
