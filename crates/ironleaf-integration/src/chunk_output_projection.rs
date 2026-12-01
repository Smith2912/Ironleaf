//! Borrowed logical projection of one fixed-geometry output-draft section.
//! Caller-declared block and biome maps do not qualify semantic registries.
//! No host renderer, wire encoding, native stage, persistence or publish permit.
//!
//! A live projection retains its source borrow:
//!
//! ```compile_fail,E0502
//! use ironleaf_integration::chunk_output_projection::{BiomeRegistryMap, project_chunk_output_section};
//! use ironleaf_integration::section_projection::{StateRegistryMap, ProjectionCredits, ProjectionLimits};
//! use ironleaf_model::BlockPos;
//! use ironleaf_world::chunk_output::{ChunkOutputDraft, Cell};
//! fn cannot_mutate(draft: &mut ChunkOutputDraft, blocks: &StateRegistryMap,
//!                 biomes: &BiomeRegistryMap, credits: &mut ProjectionCredits) {
//!     let limits = ProjectionLimits { maximum_cells: 4160, maximum_comparisons: 4160 };
//!     if let Ok(view) = project_chunk_output_section(draft, blocks, biomes, -64, limits, credits) {
//!         let _ = draft.set_block(BlockPos { x: 0, y: -64, z: 0 }, Cell::Unknown);
//!         let _ = view.blocks();
//!     }
//! }
//! ```
use crate::section_projection::{
    MAXIMUM_PROJECTION_COMPARISONS, MapLimits, ProjectedStateId, ProjectionCredits,
    ProjectionError, ProjectionLimits, SECTION_CELLS, StateRegistryMap,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_world::chunk_output::{
    ChunkOutputDraft, DraftError, MAXIMUM_Y, MINIMUM_Y, OpaqueBiomeId, QuartPos,
};

pub const SECTION_BIOME_CELLS: usize = 64;
pub const TOTAL_SECTION_CELLS: usize = SECTION_CELLS + SECTION_BIOME_CELLS;
pub const MAXIMUM_BIOME_MAPPINGS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiomeMapping {
    pub biome: OpaqueBiomeId,
    pub external_id: i32,
}

/// Separate nonnegative opaque output domain, not a block or semantic identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectedBiomeId(i32);
impl ProjectedBiomeId {
    pub fn value(self) -> i32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiomeMapError {
    InvalidLimits,
    MappingLimit,
    NegativeId(i32),
    DuplicateBiome(OpaqueBiomeId),
    AllocationCapacity,
}

#[derive(Debug)]
pub struct BiomeRegistryMap {
    entries: Vec<BiomeMapping>,
}
impl BiomeRegistryMap {
    /// Bounded explicit declarations only. Source IDs must be unique; destination
    /// aliases remain allowed, matching the existing block map's logical policy.
    pub fn new(entries: &[BiomeMapping], limits: MapLimits) -> Result<Self, BiomeMapError> {
        if limits.maximum_entries > MAXIMUM_BIOME_MAPPINGS {
            return Err(BiomeMapError::InvalidLimits);
        }
        if entries.len() > limits.maximum_entries {
            return Err(BiomeMapError::MappingLimit);
        }
        for (index, entry) in entries.iter().enumerate() {
            if entry.external_id < 0 {
                return Err(BiomeMapError::NegativeId(entry.external_id));
            }
            if entries[..index].iter().any(|old| old.biome == entry.biome) {
                return Err(BiomeMapError::DuplicateBiome(entry.biome));
            }
        }
        let mut copied = Vec::new();
        copied
            .try_reserve_exact(entries.len())
            .map_err(|_| BiomeMapError::AllocationCapacity)?;
        copied.extend_from_slice(entries);
        Ok(Self { entries: copied })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn get(&self, biome: OpaqueBiomeId) -> Option<ProjectedBiomeId> {
        self.entries
            .iter()
            .find(|entry| entry.biome == biome)
            .map(|entry| ProjectedBiomeId(entry.external_id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkOutputProjectionError {
    Projection(ProjectionError),
    Geometry,
    Draft(DraftError),
    UnmappedBiome(OpaqueBiomeId),
}

/// Borrows source and BOTH maps for the full custody of its staged logical cells.
/// Unselected draft cells may remain missing/unknown; only this section is read.
#[derive(Debug)]
pub struct ChunkOutputSectionProjection<'a> {
    _draft: &'a ChunkOutputDraft,
    _blocks: &'a StateRegistryMap,
    _biomes: &'a BiomeRegistryMap,
    blocks: Vec<ProjectedStateId>,
    biomes: Vec<ProjectedBiomeId>,
    chunk: ChunkPos,
    base_y: i32,
    comparisons: usize,
}
impl ChunkOutputSectionProjection<'_> {
    /// 4096 x-fastest, then z, then Y logical block IDs, never wire bytes.
    pub fn blocks(&self) -> &[ProjectedStateId] {
        &self.blocks
    }

    /// 64 native quart IDs in x-fastest, then z, then quart Y order.
    pub fn biomes(&self) -> &[ProjectedBiomeId] {
        &self.biomes
    }

    pub fn chunk(&self) -> ChunkPos {
        self.chunk
    }

    pub fn base_y(&self) -> i32 {
        self.base_y
    }

    /// Conservative full-map comparison charge, including the separate biome map.
    pub fn charged_work(&self) -> ProjectionCredits {
        ProjectionCredits {
            cells: TOTAL_SECTION_CELLS,
            comparisons: self.comparisons,
        }
    }
}

/// Admit aligned fixed geometry, aggregate policy/work and both allocations;
/// then resolve all requested block and biome IDs. The sole caller-credit debit
/// follows every fallible step. All failures preserve draft/maps/credits.
/// Existing comparison ceiling remains unchanged; some maximal map combinations
/// cannot fit it. No budget expansion or semantic registry claim is inferred.
pub fn project_chunk_output_section<'a>(
    draft: &'a ChunkOutputDraft,
    block_map: &'a StateRegistryMap,
    biome_map: &'a BiomeRegistryMap,
    base_y: i32,
    limits: ProjectionLimits,
    credits: &mut ProjectionCredits,
) -> Result<ChunkOutputSectionProjection<'a>, ChunkOutputProjectionError> {
    use ChunkOutputProjectionError::{Draft, Geometry, Projection, UnmappedBiome};
    if limits.maximum_cells > TOTAL_SECTION_CELLS
        || limits.maximum_comparisons > MAXIMUM_PROJECTION_COMPARISONS
    {
        return Err(Projection(ProjectionError::InvalidLimits));
    }
    if limits.maximum_cells < TOTAL_SECTION_CELLS {
        return Err(Projection(ProjectionError::CellLimit));
    }
    if base_y.rem_euclid(16) != 0
        || base_y < MINIMUM_Y
        || base_y.checked_add(16).is_none_or(|end| end > MAXIMUM_Y)
    {
        return Err(Geometry);
    }
    let comparisons = SECTION_CELLS
        .checked_mul(block_map.len())
        .and_then(|blocks| {
            SECTION_BIOME_CELLS
                .checked_mul(biome_map.len())
                .and_then(|biomes| blocks.checked_add(biomes))
        })
        .ok_or(Projection(ProjectionError::SizeOverflow))?;
    if comparisons > limits.maximum_comparisons {
        return Err(Projection(ProjectionError::ComparisonLimit));
    }
    let chunk = draft.position();
    let x = chunk
        .x
        .checked_mul(16)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    let z = chunk
        .z
        .checked_mul(16)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    x.checked_add(15)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    z.checked_add(15)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    let quart_x = chunk
        .x
        .checked_mul(4)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    let quart_z = chunk
        .z
        .checked_mul(4)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    quart_x
        .checked_add(3)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    quart_z
        .checked_add(3)
        .ok_or(Projection(ProjectionError::CoordinateOverflow))?;
    if credits.cells < TOTAL_SECTION_CELLS || credits.comparisons < comparisons {
        return Err(Projection(ProjectionError::WorkLimit));
    }
    let mut blocks = Vec::new();
    blocks
        .try_reserve_exact(SECTION_CELLS)
        .map_err(|_| Projection(ProjectionError::AllocationCapacity))?;
    let mut biomes = Vec::new();
    biomes
        .try_reserve_exact(SECTION_BIOME_CELLS)
        .map_err(|_| Projection(ProjectionError::AllocationCapacity))?;
    for dy in 0..16 {
        for dz in 0..16 {
            for dx in 0..16 {
                let source = draft
                    .block_id(BlockPos {
                        x: x + dx,
                        y: base_y + dy,
                        z: z + dz,
                    })
                    .map_err(Draft)?;
                // Caller maps declare the same local opaque word. This conversion
                // asserts neither a canonical registry nor wire-state membership.
                let state = BlockState(source.0);
                let id = block_map
                    .get(state)
                    .ok_or(Projection(ProjectionError::UnmappedState(state)))?;
                blocks.push(id);
            }
        }
    }
    for dy in 0..4 {
        for dz in 0..4 {
            for dx in 0..4 {
                let source = draft
                    .biome_id(QuartPos {
                        x: quart_x + dx,
                        y: base_y.div_euclid(4) + dy,
                        z: quart_z + dz,
                    })
                    .map_err(Draft)?;
                biomes.push(biome_map.get(source).ok_or(UnmappedBiome(source))?);
            }
        }
    }
    *credits = ProjectionCredits {
        cells: credits.cells - TOTAL_SECTION_CELLS,
        comparisons: credits.comparisons - comparisons,
    };
    Ok(ChunkOutputSectionProjection {
        _draft: draft,
        _blocks: block_map,
        _biomes: biome_map,
        blocks,
        biomes,
        chunk,
        base_y,
        comparisons,
    })
}
