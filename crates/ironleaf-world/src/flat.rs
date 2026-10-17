//! Original bounded fixed-fill slab, with opaque caller-selected internal states.
//! No registry, dimension/biome storage, wire order or game-generation claim.
use crate::{ChunkSnapshot, LocalBlockPos};
use ironleaf_model::{BlockState, ChunkPos};

pub const MAXIMUM_FLAT_CELLS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatSpec {
    pub position: ChunkPos,
    pub base_y: i32,
    /// Inclusive policy range 0..=16. Zero produces an empty loaded snapshot.
    pub height: u8,
    pub default_state: BlockState,
    pub fill_state: BlockState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatLimits {
    pub maximum_cells: usize,
    pub maximum_entries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatCredits {
    pub cells: usize,
    pub entries: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatOutput {
    pub snapshot: ChunkSnapshot,
    /// Logical slab cells, charged even when fill aliases the default.
    pub cells: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlatError {
    InvalidHeight,
    InvalidLimits,
    CoordinateOverflow,
    CellLimit,
    EntryLimit,
    WorkLimit,
    AllocationCapacity,
}

/// Stage at most 4096 cells, ordered by internal LocalBlockPos (x, y, z).
/// Every returned error preserves credits. No world owner, I/O or implicit load
/// is involved; later restore/admission validates its own capacity and custody.
pub fn initialize_flat_chunk(
    spec: FlatSpec,
    limits: FlatLimits,
    credits: &mut FlatCredits,
) -> Result<FlatOutput, FlatError> {
    if spec.height > 16 {
        return Err(FlatError::InvalidHeight);
    }
    if limits.maximum_cells > MAXIMUM_FLAT_CELLS || limits.maximum_entries > MAXIMUM_FLAT_CELLS {
        return Err(FlatError::InvalidLimits);
    }
    // Validate global horizontal extent even for empty/default-only snapshots.
    for coordinate in [spec.position.x, spec.position.z] {
        let base = i64::from(coordinate) * 16;
        i32::try_from(base).map_err(|_| FlatError::CoordinateOverflow)?;
        i32::try_from(base + 15).map_err(|_| FlatError::CoordinateOverflow)?;
    }
    if spec.height != 0 {
        spec.base_y
            .checked_add(i32::from(spec.height) - 1)
            .ok_or(FlatError::CoordinateOverflow)?;
    }
    let cells = usize::from(spec.height) * 256;
    let count = if spec.fill_state == spec.default_state {
        0
    } else {
        cells
    };
    if cells > limits.maximum_cells {
        return Err(FlatError::CellLimit);
    }
    if count > limits.maximum_entries {
        return Err(FlatError::EntryLimit);
    }
    if credits.cells < cells || credits.entries < count {
        return Err(FlatError::WorkLimit);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| FlatError::AllocationCapacity)?;
    if count != 0 {
        for x in 0..16u8 {
            for offset in 0..spec.height {
                // The last cell endpoint was checked above; offsets are 0..16.
                let y = spec.base_y + i32::from(offset);
                for z in 0..16u8 {
                    entries.push((LocalBlockPos { x, y, z }, spec.fill_state));
                }
            }
        }
    }
    credits.cells -= cells;
    credits.entries -= count;
    Ok(FlatOutput {
        snapshot: ChunkSnapshot {
            position: spec.position,
            default_state: spec.default_state,
            entries,
        },
        cells,
    })
}
