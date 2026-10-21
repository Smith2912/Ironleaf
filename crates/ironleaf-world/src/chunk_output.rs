//! Original bounded block/biome draft storage for an explicitly fixed geometry.
//!
//! The assigned envelope is [-64, 320) blocks and [-16, 80) native quart Y.
//! This storage/index contract selects no generation algorithm or native status.
//! IDs are opaque caller words, never qualified semantic or wire mappings.
//! Missing and unknown cells are retained explicitly; there is no default fill.
//! Even complete cell coverage confers no normal-generation, phase, persistence,
//! neighbor, registry, publication or delivery authority.

use core::mem::size_of;
use ironleaf_model::{BlockPos, ChunkPos};

use crate::{CHUNK_WIDTH, chunk_position, local_position};

pub const MINIMUM_Y: i32 = -64;
pub const MAXIMUM_Y: i32 = 320;
pub const QUART_WIDTH: i32 = 4;
pub const MINIMUM_QUART_Y: i32 = -16;
pub const MAXIMUM_QUART_Y: i32 = 80;
pub const BLOCK_CELLS: usize = 98_304;
pub const BIOME_CELLS: usize = 1_536;
pub const TOTAL_CELLS: usize = BLOCK_CELLS + BIOME_CELLS;

/// Opaque local block identifier. All u32 words are permitted, including zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpaqueBlockId(pub u32);

/// A separate opaque domain; this is not a block ID or verified registry entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpaqueBiomeId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell<T> {
    Missing,
    Unknown,
    Id(T),
}

pub type BlockCell = Cell<OpaqueBlockId>;
pub type BiomeCell = Cell<OpaqueBiomeId>;

/// Logical element storage only; excludes Vec/allocator overhead and caller data.
/// Complete replacement temporarily retains both the old and staged buffers.
pub const STORAGE_BYTES: usize =
    BLOCK_CELLS * size_of::<BlockCell>() + BIOME_CELLS * size_of::<BiomeCell>();

#[derive(Debug, Clone, Copy)]
pub struct DraftLimits {
    pub maximum_cells: usize,
    pub maximum_storage_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    Blocks,
    Biomes,
}

/// Global quart coordinates, not block coordinates or local section indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuartPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftError {
    CoordinateOverflow,
    CellLimit,
    StorageLimit,
    AllocationCapacity,
    OutsideVertical {
        domain: Domain,
    },
    WrongChunk {
        domain: Domain,
    },
    DomainLength {
        domain: Domain,
        expected: usize,
        actual: usize,
    },
    MissingCell {
        domain: Domain,
        index: usize,
    },
    UnknownCell {
        domain: Domain,
        index: usize,
    },
    Invariant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coverage {
    pub known: usize,
    pub missing: usize,
    pub unknown: usize,
}

/// Private owned dense domains. No infallible Clone or mutable slice is exposed.
#[derive(Debug, PartialEq, Eq)]
pub struct ChunkOutputDraft {
    position: ChunkPos,
    blocks: Vec<BlockCell>,
    biomes: Vec<BiomeCell>,
}

fn copied<T: Copy>(source: &[T]) -> Result<Vec<T>, DraftError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(source.len())
        .map_err(|_| DraftError::AllocationCapacity)?;
    result.extend_from_slice(source);
    Ok(result)
}

fn missing<T: Copy>(count: usize) -> Result<Vec<Cell<T>>, DraftError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(count)
        .map_err(|_| DraftError::AllocationCapacity)?;
    result.resize(count, Cell::Missing);
    Ok(result)
}

fn coverage<T>(cells: &[Cell<T>]) -> Coverage {
    let mut result = Coverage {
        known: 0,
        missing: 0,
        unknown: 0,
    };
    for cell in cells {
        match cell {
            Cell::Missing => result.missing += 1,
            Cell::Unknown => result.unknown += 1,
            Cell::Id(_) => result.known += 1,
        }
    }
    result
}

fn known<T: Copy>(cell: Cell<T>, domain: Domain, index: usize) -> Result<T, DraftError> {
    match cell {
        Cell::Missing => Err(DraftError::MissingCell { domain, index }),
        Cell::Unknown => Err(DraftError::UnknownCell { domain, index }),
        Cell::Id(id) => Ok(id),
    }
}

fn complete<T: Copy>(cells: &[Cell<T>], domain: Domain) -> Result<(), DraftError> {
    for (index, cell) in cells.iter().copied().enumerate() {
        known(cell, domain, index)?;
    }
    Ok(())
}

impl ChunkOutputDraft {
    /// Check full block-coordinate extent, then cell/byte budgets, before either
    /// allocation. A larger budget never enlarges the fixed logical geometry.
    pub fn new(position: ChunkPos, limits: DraftLimits) -> Result<Self, DraftError> {
        for component in [position.x, position.z] {
            component
                .checked_mul(CHUNK_WIDTH)
                .and_then(|base| base.checked_add(CHUNK_WIDTH - 1))
                .ok_or(DraftError::CoordinateOverflow)?;
        }
        if limits.maximum_cells < TOTAL_CELLS {
            return Err(DraftError::CellLimit);
        }
        if limits.maximum_storage_bytes < STORAGE_BYTES {
            return Err(DraftError::StorageLimit);
        }
        let blocks = missing(BLOCK_CELLS)?;
        let biomes = missing(BIOME_CELLS)?;
        Ok(Self {
            position,
            blocks,
            biomes,
        })
    }

    pub fn position(&self) -> ChunkPos {
        self.position
    }

    /// Original x-fastest, then z, then global Y layout. Reuses the existing
    /// Euclidean chunk/local partition, including negative world coordinates.
    pub fn block_index(&self, position: BlockPos) -> Result<usize, DraftError> {
        if !(MINIMUM_Y..MAXIMUM_Y).contains(&position.y) {
            return Err(DraftError::OutsideVertical {
                domain: Domain::Blocks,
            });
        }
        if chunk_position(position) != self.position {
            return Err(DraftError::WrongChunk {
                domain: Domain::Blocks,
            });
        }
        let local = local_position(position);
        Ok(usize::from(local.x)
            + 16 * usize::from(local.z)
            + 256 * (position.y - MINIMUM_Y) as usize)
    }

    /// Native quart layout is x-fastest, then z, then global quart Y. A four-cell
    /// quart row spans the same chunk as a sixteen-cell block row.
    pub fn biome_index(&self, position: QuartPos) -> Result<usize, DraftError> {
        if !(MINIMUM_QUART_Y..MAXIMUM_QUART_Y).contains(&position.y) {
            return Err(DraftError::OutsideVertical {
                domain: Domain::Biomes,
            });
        }
        if position.x.div_euclid(QUART_WIDTH) != self.position.x
            || position.z.div_euclid(QUART_WIDTH) != self.position.z
        {
            return Err(DraftError::WrongChunk {
                domain: Domain::Biomes,
            });
        }
        Ok(position.x.rem_euclid(QUART_WIDTH) as usize
            + 4 * position.z.rem_euclid(QUART_WIDTH) as usize
            + 16 * (position.y - MINIMUM_QUART_Y) as usize)
    }

    pub fn block_cells(&self) -> &[BlockCell] {
        &self.blocks
    }

    pub fn biome_cells(&self) -> &[BiomeCell] {
        &self.biomes
    }

    pub fn block_coverage(&self) -> Coverage {
        coverage(&self.blocks)
    }

    pub fn biome_coverage(&self) -> Coverage {
        coverage(&self.biomes)
    }

    pub fn block_cell(&self, position: BlockPos) -> Result<BlockCell, DraftError> {
        self.blocks
            .get(self.block_index(position)?)
            .copied()
            .ok_or(DraftError::Invariant)
    }

    pub fn biome_cell(&self, position: QuartPos) -> Result<BiomeCell, DraftError> {
        self.biomes
            .get(self.biome_index(position)?)
            .copied()
            .ok_or(DraftError::Invariant)
    }

    pub fn block_id(&self, position: BlockPos) -> Result<OpaqueBlockId, DraftError> {
        let index = self.block_index(position)?;
        known(self.block_cell(position)?, Domain::Blocks, index)
    }

    pub fn biome_id(&self, position: QuartPos) -> Result<OpaqueBiomeId, DraftError> {
        let index = self.biome_index(position)?;
        known(self.biome_cell(position)?, Domain::Biomes, index)
    }

    /// A failed coordinate admission leaves every cell unchanged. Missing and
    /// unknown may be written during draft construction; neither reads as an ID.
    pub fn set_block(
        &mut self,
        position: BlockPos,
        cell: BlockCell,
    ) -> Result<BlockCell, DraftError> {
        let index = self.block_index(position)?;
        let previous = self.blocks.get_mut(index).ok_or(DraftError::Invariant)?;
        Ok(core::mem::replace(previous, cell))
    }

    pub fn set_biome(
        &mut self,
        position: QuartPos,
        cell: BiomeCell,
    ) -> Result<BiomeCell, DraftError> {
        let index = self.biome_index(position)?;
        let previous = self.biomes.get_mut(index).ok_or(DraftError::Invariant)?;
        Ok(core::mem::replace(previous, cell))
    }

    /// Cells only: scans blocks before biomes and each domain in stored order.
    /// This check creates no stage token, qualified generator or publish right.
    pub fn require_complete(&self) -> Result<(), DraftError> {
        complete(&self.blocks, Domain::Blocks)?;
        complete(&self.biomes, Domain::Biomes)
    }

    /// Both exact lengths precede cell checks. All cell checks and both fallible
    /// staging allocations precede replacing either domain. Refusal preserves
    /// the prior draft, including opaque words and Missing/Unknown distinctions.
    pub fn replace_complete(
        &mut self,
        blocks: &[BlockCell],
        biomes: &[BiomeCell],
    ) -> Result<(), DraftError> {
        for (domain, actual, expected) in [
            (Domain::Blocks, blocks.len(), BLOCK_CELLS),
            (Domain::Biomes, biomes.len(), BIOME_CELLS),
        ] {
            if actual != expected {
                return Err(DraftError::DomainLength {
                    domain,
                    expected,
                    actual,
                });
            }
        }
        complete(blocks, Domain::Blocks)?;
        complete(biomes, Domain::Biomes)?;
        let next_blocks = copied(blocks)?;
        let next_biomes = copied(biomes)?;
        self.blocks = next_blocks;
        self.biomes = next_biomes;
        Ok(())
    }
}
