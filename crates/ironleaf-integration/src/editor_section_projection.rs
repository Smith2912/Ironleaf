//! Original caller-mapped logical cells from coherent one-chunk editor custody.
//! No registry membership, wire section format, send permit or durability claim.
use crate::{
    edit_owner::ChunkEditor,
    section_projection::{
        MAXIMUM_PROJECTION_COMPARISONS, ProjectedStateId, ProjectionCredits, ProjectionError,
        ProjectionLimits, SECTION_CELLS, StateRegistryMap,
    },
};
use ironleaf_model::{BlockPos, ChunkPos};

/// Both immutable borrows span the projection's custody. Metadata describes the
/// borrowed editor; a saved generation does not certify these cells as durable.
#[derive(Debug)]
pub struct EditorSectionProjection<'a> {
    _editor: &'a ChunkEditor,
    _map: &'a StateRegistryMap,
    cells: Vec<ProjectedStateId>,
    chunk: ChunkPos,
    base_y: i32,
    chunk_revision: u64,
    persisted_generation: Option<u64>,
}

impl EditorSectionProjection<'_> {
    /// Exactly 4096 cells in original x-fastest, then z, then y order.
    /// This is a logical layout, not a Minecraft wire section encoding.
    pub fn cells(&self) -> &[ProjectedStateId] {
        &self.cells
    }
    pub fn chunk(&self) -> ChunkPos {
        self.chunk
    }
    pub fn base_y(&self) -> i32 {
        self.base_y
    }
    /// The editor mutation revision, independent of any persisted generation.
    pub fn chunk_revision(&self) -> u64 {
        self.chunk_revision
    }
    pub fn persisted_generation(&self) -> Option<u64> {
        self.persisted_generation
    }
}

/// Dirty editors are accepted as logical source state. All returned errors leave
/// caller credits unchanged; complete staged output precedes the sole debit.
pub fn project_editor_section<'a>(
    editor: &'a ChunkEditor,
    map: &'a StateRegistryMap,
    base_y: i32,
    limits: ProjectionLimits,
    credits: &mut ProjectionCredits,
) -> Result<EditorSectionProjection<'a>, ProjectionError> {
    if limits.maximum_cells > SECTION_CELLS
        || limits.maximum_comparisons > MAXIMUM_PROJECTION_COMPARISONS
    {
        return Err(ProjectionError::InvalidLimits);
    }
    if limits.maximum_cells < SECTION_CELLS {
        return Err(ProjectionError::CellLimit);
    }
    let comparisons = SECTION_CELLS
        .checked_mul(map.len())
        .ok_or(ProjectionError::SizeOverflow)?;
    if comparisons > limits.maximum_comparisons {
        return Err(ProjectionError::ComparisonLimit);
    }
    let chunk = editor.position();
    let x = chunk
        .x
        .checked_mul(16)
        .ok_or(ProjectionError::CoordinateOverflow)?;
    let z = chunk
        .z
        .checked_mul(16)
        .ok_or(ProjectionError::CoordinateOverflow)?;
    x.checked_add(15)
        .ok_or(ProjectionError::CoordinateOverflow)?;
    z.checked_add(15)
        .ok_or(ProjectionError::CoordinateOverflow)?;
    base_y
        .checked_add(15)
        .ok_or(ProjectionError::CoordinateOverflow)?;
    if credits.cells < SECTION_CELLS || credits.comparisons < comparisons {
        return Err(ProjectionError::WorkLimit);
    }
    let mut cells = Vec::new();
    cells
        .try_reserve_exact(SECTION_CELLS)
        .map_err(|_| ProjectionError::AllocationCapacity)?;
    for dy in 0..16 {
        for dz in 0..16 {
            for dx in 0..16 {
                let state = editor
                    .block(BlockPos {
                        x: x + dx,
                        y: base_y + dy,
                        z: z + dz,
                    })
                    .map_err(ProjectionError::World)?;
                let id = map
                    .get(state)
                    .ok_or(ProjectionError::UnmappedState(state))?;
                cells.push(id);
            }
        }
    }
    credits.cells -= SECTION_CELLS;
    credits.comparisons -= comparisons;
    Ok(EditorSectionProjection {
        _editor: editor,
        _map: map,
        cells,
        chunk,
        base_y,
        chunk_revision: editor.revision(),
        persisted_generation: editor.persisted_generation(),
    })
}

const _: () = assert!(core::mem::size_of::<EditorSectionProjection<'static>>() <= 128);
