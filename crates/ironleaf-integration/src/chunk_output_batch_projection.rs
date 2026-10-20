//! Original all-or-nothing logical batch of the 24 fixed draft sections.
//! Reuses the unchanged borrowed section adapter against private working credits.
//! No packet, host, semantic registry, generation/stage, persistence or publish
//! authority is established by successfully returning these logical buffers.
//!
//! Source custody survives through the whole batch:
//!
//! ```compile_fail,E0502
//! use ironleaf_integration::chunk_output_batch_projection::{BatchLimits, project_chunk_output_batch};
//! use ironleaf_integration::chunk_output_projection::BiomeRegistryMap;
//! use ironleaf_integration::section_projection::{StateRegistryMap, ProjectionCredits};
//! use ironleaf_model::BlockPos;
//! use ironleaf_world::chunk_output::{ChunkOutputDraft, Cell};
//! fn cannot_mutate(draft: &mut ChunkOutputDraft, blocks: &StateRegistryMap,
//!                 biomes: &BiomeRegistryMap, limits: BatchLimits,
//!                 credits: &mut ProjectionCredits) {
//!     if let Ok(batch) = project_chunk_output_batch(draft, blocks, biomes, limits, credits) {
//!         let _ = draft.set_block(BlockPos { x: 0, y: -64, z: 0 }, Cell::Unknown);
//!         let _ = batch.sections();
//!     }
//! }
//! ```
use core::mem::size_of;
use ironleaf_model::ChunkPos;
use ironleaf_world::chunk_output::{BIOME_CELLS, BLOCK_CELLS, ChunkOutputDraft, MINIMUM_Y};

use crate::chunk_output_projection::{
    BiomeRegistryMap, ChunkOutputProjectionError, ChunkOutputSectionProjection, ProjectedBiomeId,
    SECTION_BIOME_CELLS, TOTAL_SECTION_CELLS, project_chunk_output_section,
};
use crate::section_projection::{
    MAXIMUM_PROJECTION_COMPARISONS, ProjectedStateId, ProjectionCredits, ProjectionLimits,
    SECTION_CELLS, StateRegistryMap,
};

pub const SECTION_COUNT: usize = 24;
pub const BATCH_CELLS: usize = SECTION_COUNT * TOTAL_SECTION_CELLS;
// Keep allocation accounting tied to the unchanged section/domain cardinalities.
const _: [(); BLOCK_CELLS] = [(); SECTION_COUNT * SECTION_CELLS];
const _: [(); BIOME_CELLS] = [(); SECTION_COUNT * SECTION_BIOME_CELLS];
/// Logical heap element bytes: outer section records and all block/biome cells.
/// Excludes allocator overhead, borrowed draft/maps and any caller's prior batch.
pub const BATCH_STORAGE_BYTES: usize = SECTION_COUNT
    * size_of::<ChunkOutputSectionProjection<'static>>()
    + BLOCK_CELLS * size_of::<ProjectedStateId>()
    + BIOME_CELLS * size_of::<ProjectedBiomeId>();

#[derive(Debug, Clone, Copy)]
pub struct BatchLimits {
    pub maximum_cells: usize,
    pub maximum_comparisons: usize,
    pub maximum_storage_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    InvalidLimits,
    CellLimit,
    StorageLimit,
    SizeOverflow,
    ComparisonLimit,
    WorkLimit,
    AllocationCapacity,
    Section {
        index: usize,
        error: ChunkOutputProjectionError,
    },
    Invariant,
}

/// Read-only ordered section buffers; every section retains source/map borrows.
#[derive(Debug)]
pub struct ChunkOutputProjectionBatch<'a> {
    sections: Vec<ChunkOutputSectionProjection<'a>>,
    chunk: ChunkPos,
    comparisons: usize,
}
impl<'a> ChunkOutputProjectionBatch<'a> {
    /// Exactly 24 sections, ascending baseY -64,-48,...,304.
    pub fn sections(&self) -> &[ChunkOutputSectionProjection<'a>] {
        &self.sections
    }

    pub fn chunk(&self) -> ChunkPos {
        self.chunk
    }

    pub fn charged_work(&self) -> ProjectionCredits {
        ProjectionCredits {
            cells: BATCH_CELLS,
            comparisons: self.comparisons,
        }
    }
}

/// Check all aggregate cell/comparison/logical-allocation bounds before staging.
/// Caller credits remain untouched until all 24 section projections succeed.
/// A late error drops this call's private sections, never any prior caller batch.
pub fn project_chunk_output_batch<'a>(
    draft: &'a ChunkOutputDraft,
    block_map: &'a StateRegistryMap,
    biome_map: &'a BiomeRegistryMap,
    limits: BatchLimits,
    credits: &mut ProjectionCredits,
) -> Result<ChunkOutputProjectionBatch<'a>, BatchError> {
    if limits.maximum_cells > BATCH_CELLS
        || limits.maximum_comparisons > MAXIMUM_PROJECTION_COMPARISONS
    {
        return Err(BatchError::InvalidLimits);
    }
    if limits.maximum_cells < BATCH_CELLS {
        return Err(BatchError::CellLimit);
    }
    if limits.maximum_storage_bytes < BATCH_STORAGE_BYTES {
        return Err(BatchError::StorageLimit);
    }
    let per_section = SECTION_CELLS
        .checked_mul(block_map.len())
        .and_then(|blocks| {
            SECTION_BIOME_CELLS
                .checked_mul(biome_map.len())
                .and_then(|biomes| blocks.checked_add(biomes))
        })
        .ok_or(BatchError::SizeOverflow)?;
    let comparisons = per_section
        .checked_mul(SECTION_COUNT)
        .ok_or(BatchError::SizeOverflow)?;
    if comparisons > limits.maximum_comparisons {
        return Err(BatchError::ComparisonLimit);
    }
    if credits.cells < BATCH_CELLS || credits.comparisons < comparisons {
        return Err(BatchError::WorkLimit);
    }
    let mut sections = Vec::new();
    sections
        .try_reserve_exact(SECTION_COUNT)
        .map_err(|_| BatchError::AllocationCapacity)?;
    let mut private_work = ProjectionCredits {
        cells: BATCH_CELLS,
        comparisons,
    };
    for index in 0..SECTION_COUNT {
        let section = project_chunk_output_section(
            draft,
            block_map,
            biome_map,
            MINIMUM_Y + 16 * index as i32,
            ProjectionLimits {
                maximum_cells: TOTAL_SECTION_CELLS,
                maximum_comparisons: per_section,
            },
            &mut private_work,
        )
        .map_err(|error| BatchError::Section { index, error })?;
        sections.push(section);
    }
    if private_work.cells != 0 || private_work.comparisons != 0 {
        return Err(BatchError::Invariant);
    }
    let result = ChunkOutputProjectionBatch {
        sections,
        chunk: draft.position(),
        comparisons,
    };
    *credits = ProjectionCredits {
        cells: credits.cells - BATCH_CELLS,
        comparisons: credits.comparisons - comparisons,
    };
    Ok(result)
}
