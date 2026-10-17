//! Original logical resident cells mapped only by explicit caller declarations.
//! No release registry membership, palette packing, packet or phase progression.
use crate::session::WorldSession;
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};

pub const SECTION_WIDTH: usize = 16;
pub const SECTION_CELLS: usize = 4096;
pub const MAXIMUM_STATE_MAPPINGS: usize = 4096;
pub const MAXIMUM_PROJECTION_COMPARISONS: usize = 16_777_216;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateMapping {
    pub state: BlockState,
    pub external_id: i32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapLimits {
    pub maximum_entries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectionLimits {
    pub maximum_cells: usize,
    pub maximum_comparisons: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectionCredits {
    pub cells: usize,
    pub comparisons: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionError {
    InvalidLimits,
    MappingLimit,
    DuplicateState(BlockState),
    NegativeId(i32),
    NotLoaded,
    CoordinateOverflow,
    CellLimit,
    ComparisonLimit,
    WorkLimit,
    UnmappedState(BlockState),
    World(WorldError),
    AllocationCapacity,
    SizeOverflow,
}
/// A nonnegative caller-declared opaque number, not verified registry membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectedStateId(i32);
impl ProjectedStateId {
    pub fn value(self) -> i32 {
        self.0
    }
}

#[derive(Debug)]
pub struct StateRegistryMap {
    entries: Vec<StateMapping>,
}
impl StateRegistryMap {
    /// Source states must be unique. Explicit destination aliases remain allowed.
    pub fn new(entries: &[StateMapping], limits: MapLimits) -> Result<Self, ProjectionError> {
        if limits.maximum_entries > MAXIMUM_STATE_MAPPINGS {
            return Err(ProjectionError::InvalidLimits);
        }
        if entries.len() > limits.maximum_entries {
            return Err(ProjectionError::MappingLimit);
        }
        for (index, entry) in entries.iter().enumerate() {
            if entry.external_id < 0 {
                return Err(ProjectionError::NegativeId(entry.external_id));
            }
            if entries[..index]
                .iter()
                .any(|previous| previous.state == entry.state)
            {
                return Err(ProjectionError::DuplicateState(entry.state));
            }
        }
        let mut copied = Vec::new();
        copied
            .try_reserve_exact(entries.len())
            .map_err(|_| ProjectionError::AllocationCapacity)?;
        copied.extend_from_slice(entries);
        Ok(Self { entries: copied })
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub(crate) fn get(&self, state: BlockState) -> Option<ProjectedStateId> {
        self.entries
            .iter()
            .find(|entry| entry.state == state)
            .map(|entry| ProjectedStateId(entry.external_id))
    }
}

/// The immutable owner/map borrows span all projection custody. Observed counters
/// are informational: no owned send token or unload/reload freshness claim.
#[derive(Debug)]
pub struct SectionProjection<'a> {
    _session: &'a WorldSession,
    _map: &'a StateRegistryMap,
    cells: Vec<ProjectedStateId>,
    chunk: ChunkPos,
    base_y: i32,
    world_step: u64,
    chunk_revision: u64,
}
impl SectionProjection<'_> {
    /// Original x-fastest, then z, then y layout; not a wire section encoding.
    pub fn cells(&self) -> &[ProjectedStateId] {
        &self.cells
    }
    pub fn chunk(&self) -> ChunkPos {
        self.chunk
    }
    pub fn base_y(&self) -> i32 {
        self.base_y
    }
    pub fn world_step(&self) -> u64 {
        self.world_step
    }
    pub fn chunk_revision(&self) -> u64 {
        self.chunk_revision
    }
}

pub fn project_resident_section<'a>(
    session: &'a WorldSession,
    map: &'a StateRegistryMap,
    chunk: ChunkPos,
    base_y: i32,
    limits: ProjectionLimits,
    credits: &mut ProjectionCredits,
) -> Result<SectionProjection<'a>, ProjectionError> {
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
    // All endpoints are proved before output allocation, debit or resident reads.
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
    let resident = session.resident(chunk).ok_or(ProjectionError::NotLoaded)?;
    let chunk_revision = resident.revision();
    if credits.cells < SECTION_CELLS || credits.comparisons < comparisons {
        return Err(ProjectionError::WorkLimit);
    }
    let mut cells = Vec::new();
    cells
        .try_reserve_exact(SECTION_CELLS)
        .map_err(|_| ProjectionError::AllocationCapacity)?;
    credits.cells -= SECTION_CELLS;
    credits.comparisons -= comparisons;
    for dy in 0..16 {
        for dz in 0..16 {
            for dx in 0..16 {
                let state = session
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
    Ok(SectionProjection {
        _session: session,
        _map: map,
        cells,
        chunk,
        base_y,
        world_step: session.step(),
        chunk_revision,
    })
}
