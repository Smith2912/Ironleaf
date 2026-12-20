//! Share only undecorated terrain where the two halves of one view meet.
//! Both planners still visit every source in order and keep their own
//! structure starts. Never cache a block affected by a structure hook.
use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};

const HALF_WIDTH: i32 = 3;
const SLOTS: usize = 6 * 32;
const RUN_LIMIT: usize = 4096;
const UPDATE_LIMIT: usize = 512;

struct Column {
    pos: ChunkPos,
    biomes: Vec<BiomeId>,
    mask: Option<CarvingMask>,
    runs: Box<[(VanillaBlockState, u32)]>,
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

    pub(super) fn slot(&self, pos: ChunkPos) -> Option<usize> {
        // Source groups can reach two columns past their target. Their
        // terrain halo reaches one further column.
        let dx = pos.x.saturating_sub(self.split_x.load(Ordering::Relaxed));
        (-HALF_WIDTH..HALF_WIDTH)
            .contains(&dx)
            .then(|| (dx + HALF_WIDTH) as usize * 32 + (pos.z & 31) as usize)
    }

    pub(super) fn load(&self, slot: usize, plan: &ProtoPlan) -> Option<TerrainCells> {
        let cached = {
            let slots = self.slots.try_lock().ok()?;
            Arc::clone(slots.get(slot)?.as_ref()?)
        };
        if cached.pos != plan.chunk
            || cached.biomes != plan.padded_biomes
            || cached.mask != plan.mask
        {
            return None;
        }
        let mut blocks = Vec::with_capacity(256 * plan.gen_height);
        for &(state, len) in &cached.runs {
            blocks.resize(blocks.len() + len as usize, state);
        }
        Some((blocks, cached.updates.to_vec()))
    }

    // At most 192 entries, each with 4096 runs, 512 scheduled updates,
    // one 6×6×96 biome grid and one 16×16×376 carve mask. The encoded
    // data is prepared outside the lock. A busy cache is just a miss.
    pub(super) fn store(
        &self,
        slot: usize,
        pos: ChunkPos,
        biomes: Vec<BiomeId>,
        mask: Option<CarvingMask>,
        blocks: &[VanillaBlockState],
        updates: &[[i32; 3]],
    ) {
        if updates.len() > UPDATE_LIMIT {
            return;
        }
        let runs: Box<[_]> = blocks
            .chunk_by(|a, b| a == b)
            .take(RUN_LIMIT + 1)
            .map(|run| (run[0], run.len() as u32))
            .collect();
        if runs.len() > RUN_LIMIT {
            return;
        }
        let column = Arc::new(Column {
            pos,
            biomes,
            mask,
            runs,
            updates: updates.into(),
        });
        if let Ok(mut slots) = self.slots.try_lock() {
            if slots.is_empty() {
                slots.resize_with(SLOTS, || None);
            }
            slots[slot] = Some(column);
        }
    }
}
