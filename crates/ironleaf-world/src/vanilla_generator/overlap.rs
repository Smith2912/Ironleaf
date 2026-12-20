//! Share only undecorated terrain where workers in one view overlap.
//! Both planners still visit every source in order and keep their own
//! structure starts. Never cache a block affected by a structure hook.
use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};

const HALF_WIDTH: i32 = 3;
// A full 27×27 lighting area with a three-column decoration apron.
// The same table serves smaller views and remains bounded after teleports.
const WIDTH: usize = 34;
const SLOTS: usize = WIDTH * WIDTH;
const GRID: i32 = i32::MIN;
const UPDATE_LIMIT: usize = 512;

pub(super) struct Column {
    pub(super) decoration: std::sync::OnceLock<decoration::Shared>,
    surface: BiomeId,
    pos: ChunkPos,
    biomes: Vec<BiomeId>,
    mask: Option<CarvingMask>,
    runs: PackedRuns,
    updates: Box<[[i32; 3]]>,
}

// One instance per generator family (same immutable dimension and seed).
// The center is a cache hint. Even during a teleport the actual key is
// always checked under the lock before any data can be reused.
pub(super) struct Overlap {
    split_x: AtomicI32,
    slots: Mutex<Vec<Option<Arc<Column>>>>,
}

impl Default for Overlap {
    fn default() -> Self {
        Self {
            split_x: AtomicI32::new(i32::MAX),
            slots: Mutex::default(),
        }
    }
}

impl Overlap {
    pub(super) fn set_split(&self, x: i32) {
        self.split_x.store(x, Ordering::Relaxed);
    }

    pub(super) fn set_grid(&self) {
        // The generator rejects coordinates outside the block address space.
        self.split_x.store(GRID, Ordering::Relaxed);
    }

    pub(super) fn slot(&self, pos: ChunkPos) -> Option<usize> {
        // Source groups can reach two columns past their target. Their
        // terrain halo reaches one further column.
        let split = self.split_x.load(Ordering::Relaxed);
        if split == GRID {
            let slot = |v: i32| v.rem_euclid(WIDTH as i32) as usize;
            return Some(slot(pos.x) * WIDTH + slot(pos.z));
        }
        let dx = pos.x.saturating_sub(split);
        (-HALF_WIDTH..HALF_WIDTH)
            .contains(&dx)
            .then(|| (dx + HALF_WIDTH) as usize * 32 + (pos.z & 31) as usize)
    }

    pub(super) fn load(
        &self,
        slot: usize,
        plan: &ProtoPlan,
    ) -> Option<(TerrainCells, PackedRuns, std::sync::Weak<Column>)> {
        let cached = {
            let slots = self.slots.try_lock().ok()?;
            Arc::clone(slots.get(slot)?.as_ref()?)
        };
        if cached.pos != plan.chunk
            || cached.surface != plan.surface_biome
            || cached.biomes != plan.padded_biomes
            || cached.mask != plan.mask
        {
            return None;
        }
        let mut blocks = Vec::with_capacity(256 * plan.gen_height);
        for &(state, len) in &cached.runs {
            blocks.resize(blocks.len() + len as usize, state);
        }
        Some((
            (blocks, cached.updates.to_vec()),
            cached.runs.clone(),
            Arc::downgrade(&cached),
        ))
    }

    // At most 1156 entries, each with 4096 runs, 512 scheduled updates,
    // one 6×6×96 biome grid and one 16×16×376 carve mask. The encoded
    // data is prepared outside the lock. A busy cache is just a miss.
    pub(super) fn store(
        &self,
        slot: usize,
        key: (ChunkPos, BiomeId),
        biomes: Vec<BiomeId>,
        mask: Option<CarvingMask>,
        runs: &[(VanillaBlockState, u32)],
        updates: &[[i32; 3]],
    ) -> std::sync::Weak<Column> {
        if updates.len() > UPDATE_LIMIT || runs.len() > MAX_HOT_RUNS {
            return std::sync::Weak::new();
        }
        let column = Arc::new(Column {
            decoration: Default::default(),
            surface: key.1,
            pos: key.0,
            biomes,
            mask,
            runs: runs.into(),
            updates: updates.into(),
        });
        if let Ok(mut slots) = self.slots.try_lock() {
            if slots.is_empty() {
                slots.resize_with(SLOTS, || None);
            }
            let version = Arc::downgrade(&column);
            slots[slot] = Some(column);
            return version;
        }
        std::sync::Weak::new()
    }
}
