//! Original logical resident cells mapped only by explicit caller declarations,
//! plus O(1) canonical MC 26.3 state projection without quadratic comparison budgets.
use crate::{edit_owner::ChunkEditor, session::WorldSession};
use ironleaf_model::{
    BIOME_COUNT, BiomeId, BlockPos, BlockState, ChunkPos, MAX_VANILLA_BLOCK_STATE,
    VANILLA_BLOCK_STATE_COUNT as MODEL_VANILLA_BLOCK_STATE_COUNT, VanillaBlockState, WorldError,
};
use ironleaf_world::{ChunkSectionView, ChunkStore};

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

pub const VANILLA_BLOCK_STATE_COUNT: usize = MODEL_VANILLA_BLOCK_STATE_COUNT;
pub const VANILLA_BIOME_COUNT: usize = BIOME_COUNT;
pub const SECTION_BIOME_CELLS: usize = 64;

/// O(1) canonical MC 26.3 block-state and biome projection map (`0..=35722` and `0..=66`).
/// Uses zero-allocation identity mapping by default or direct LUT indexing when overrides exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanillaProjectionMap {
    block_lut: Option<Box<[i32]>>,
    biome_lut: Option<[i32; BIOME_COUNT]>,
}

impl Default for VanillaProjectionMap {
    fn default() -> Self {
        Self::identity()
    }
}

impl VanillaProjectionMap {
    /// Zero-allocation identity mapping for canonical `VanillaBlockState(0..=35722)`
    /// and `BiomeId(0..=66)`.
    pub const fn identity() -> Self {
        Self {
            block_lut: None,
            biome_lut: None,
        }
    }

    /// Construct an O(1) lookup-table projection map from complete block and biome LUTs.
    pub fn from_lut(
        block_lut: Vec<i32>,
        biome_lut: [i32; BIOME_COUNT],
    ) -> Result<Self, ProjectionError> {
        if block_lut.len() != VANILLA_BLOCK_STATE_COUNT {
            return Err(ProjectionError::MappingLimit);
        }
        for &id in &block_lut {
            if id < 0 {
                return Err(ProjectionError::NegativeId(id));
            }
        }
        for &id in &biome_lut {
            if id < 0 {
                return Err(ProjectionError::NegativeId(id));
            }
        }
        Ok(Self {
            block_lut: Some(block_lut.into_boxed_slice()),
            biome_lut: Some(biome_lut),
        })
    }

    /// Construct an O(1) lookup-table projection map starting from canonical identity
    /// and applying explicit block and biome ID overrides.
    pub fn from_overrides(
        block_overrides: &[(VanillaBlockState, i32)],
        biome_overrides: &[(BiomeId, i32)],
    ) -> Result<Self, ProjectionError> {
        if block_overrides.is_empty() && biome_overrides.is_empty() {
            return Ok(Self::identity());
        }
        let block_lut = if block_overrides.is_empty() {
            None
        } else {
            let mut lut = Vec::new();
            lut.try_reserve_exact(VANILLA_BLOCK_STATE_COUNT)
                .map_err(|_| ProjectionError::AllocationCapacity)?;
            for raw in 0..=MAX_VANILLA_BLOCK_STATE {
                lut.push(raw as i32);
            }
            for &(state, external_id) in block_overrides {
                if external_id < 0 {
                    return Err(ProjectionError::NegativeId(external_id));
                }
                let slot = lut
                    .get_mut(state.0 as usize)
                    .ok_or(ProjectionError::UnmappedState(state.as_block_state()))?;
                *slot = external_id;
            }
            Some(lut.into_boxed_slice())
        };
        let biome_lut = if biome_overrides.is_empty() {
            None
        } else {
            let mut lut = [0_i32; BIOME_COUNT];
            for (idx, slot) in lut.iter_mut().enumerate() {
                *slot = idx as i32;
            }
            for &(biome, external_id) in biome_overrides {
                if external_id < 0 {
                    return Err(ProjectionError::NegativeId(external_id));
                }
                let slot = lut
                    .get_mut(usize::from(biome.0))
                    .ok_or(ProjectionError::InvalidLimits)?;
                *slot = external_id;
            }
            Some(lut)
        };
        Ok(Self {
            block_lut,
            biome_lut,
        })
    }

    #[inline]
    pub const fn is_identity(&self) -> bool {
        self.block_lut.is_none() && self.biome_lut.is_none()
    }

    #[inline]
    pub fn map_vanilla_block(
        &self,
        state: VanillaBlockState,
    ) -> Result<ProjectedStateId, ProjectionError> {
        let idx = state.0 as usize;
        if idx >= VANILLA_BLOCK_STATE_COUNT {
            return Err(ProjectionError::UnmappedState(state.as_block_state()));
        }
        let mapped = match &self.block_lut {
            None => state.0 as i32,
            Some(lut) => lut[idx],
        };
        Ok(ProjectedStateId(mapped))
    }

    #[inline]
    pub fn map_block(&self, state: BlockState) -> Result<ProjectedStateId, ProjectionError> {
        self.map_vanilla_block(VanillaBlockState(state.0))
    }

    #[inline]
    pub fn map_biome(&self, biome: BiomeId) -> Result<i32, ProjectionError> {
        let idx = usize::from(biome.0);
        if idx >= BIOME_COUNT {
            return Err(ProjectionError::UnmappedState(BlockState(u32::from(
                biome.0,
            ))));
        }
        Ok(match &self.biome_lut {
            None => i32::from(biome.0),
            Some(lut) => lut[idx],
        })
    }

    /// Project one paletted `ChunkSectionView` into 4096 YZX-ordered wire IDs in O(4096).
    pub fn project_section_view(
        &self,
        view: ChunkSectionView<'_>,
    ) -> Result<Vec<i32>, ProjectionError> {
        let mut cells = Vec::new();
        cells
            .try_reserve_exact(SECTION_CELLS)
            .map_err(|_| ProjectionError::AllocationCapacity)?;
        match view {
            ChunkSectionView::SingleValue(state) => {
                let id = self.map_block(state)?.value();
                cells.resize(SECTION_CELLS, id);
            }
            ChunkSectionView::Indirect {
                palette,
                bits_per_entry,
                data,
                ..
            } => {
                if palette.len() > 256 || bits_per_entry == 0 || bits_per_entry > 8 {
                    return Err(ProjectionError::InvalidLimits);
                }
                let mut pal_ids = [0_i32; 256];
                for (i, &state) in palette.iter().enumerate() {
                    pal_ids[i] = self.map_block(state)?.value();
                }
                let bits = usize::from(bits_per_entry);
                let lanes = 64 / bits;
                let mask = (1_u64 << bits) - 1;
                for &word in data {
                    if cells.len() >= SECTION_CELLS {
                        break;
                    }
                    let take = (SECTION_CELLS - cells.len()).min(lanes);
                    let mut w = word;
                    for _ in 0..take {
                        let pi = (w & mask) as usize;
                        w >>= bits;
                        if pi >= palette.len() {
                            return Err(ProjectionError::InvalidLimits);
                        }
                        cells.push(pal_ids[pi]);
                    }
                }
                if cells.len() != SECTION_CELLS {
                    return Err(ProjectionError::CellLimit);
                }
            }
            ChunkSectionView::Direct { data, .. } => {
                let mut last: Option<(BlockState, i32)> = None;
                for &state in data.iter() {
                    let id = match last {
                        Some((prev, prev_id)) if prev == state => prev_id,
                        _ => {
                            let id = self.map_block(state)?.value();
                            last = Some((state, id));
                            id
                        }
                    };
                    cells.push(id);
                }
            }
        }
        Ok(cells)
    }
}

/// Projected YZX block-state IDs and 4x4x4 quart biome IDs for one chunk section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanillaProjectedSection {
    pub chunk: ChunkPos,
    pub section_index: usize,
    pub base_y: i32,
    pub blocks: Vec<i32>,
    pub biomes: [i32; SECTION_BIOME_CELLS],
}

/// Project all sections of a resident `ChunkEditor` chunk in O(sections * 4096)
/// using canonical O(1) identity/LUT lookup (zero quadratic comparison budget).
pub fn project_vanilla_chunk_sections(
    editor: &ChunkEditor,
    chunk: ChunkPos,
    map: &VanillaProjectionMap,
    biome_sections: &[[BiomeId; SECTION_BIOME_CELLS]],
) -> Result<Vec<VanillaProjectedSection>, ProjectionError> {
    project_vanilla_store_sections(editor.chunk_store(), chunk, map, biome_sections)
}

/// Project all sections of a resident `ChunkStore` chunk in O(sections * 4096)
/// using canonical O(1) identity/LUT lookup (zero quadratic comparison budget).
pub fn project_vanilla_store_sections(
    store: &ChunkStore,
    chunk: ChunkPos,
    map: &VanillaProjectionMap,
    biome_sections: &[[BiomeId; SECTION_BIOME_CELLS]],
) -> Result<Vec<VanillaProjectedSection>, ProjectionError> {
    let geometry = store.geometry();
    if biome_sections.len() != geometry.section_count {
        return Err(ProjectionError::InvalidLimits);
    }
    for axis in [chunk.x, chunk.z] {
        axis.checked_mul(16)
            .and_then(|base| base.checked_add(15))
            .ok_or(ProjectionError::CoordinateOverflow)?;
    }
    let views = store
        .chunk_section_views(chunk)
        .ok_or(ProjectionError::NotLoaded)?;
    if views.len() != geometry.section_count {
        return Err(ProjectionError::InvalidLimits);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(geometry.section_count)
        .map_err(|_| ProjectionError::AllocationCapacity)?;
    for (section_index, (&view, biome_quarts)) in
        views.iter().zip(biome_sections.iter()).enumerate()
    {
        let base_y = geometry.min_y + (section_index as i32) * 16;
        let blocks = map.project_section_view(view)?;
        let mut biomes = [0_i32; SECTION_BIOME_CELLS];
        for (dst, &biome) in biomes.iter_mut().zip(biome_quarts.iter()) {
            *dst = map.map_biome(biome)?;
        }
        out.push(VanillaProjectedSection {
            chunk,
            section_index,
            base_y,
            blocks,
            biomes,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod vanilla_projection_tests {
    use super::*;
    use ironleaf_model::{BlockWorld, DimensionGeometry};
    use ironleaf_world::ChunkStore;

    #[test]
    fn identity_projection_handles_all_35723_states_and_67_biomes_in_o1()
    -> Result<(), ProjectionError> {
        let map = VanillaProjectionMap::identity();
        assert!(map.is_identity());
        assert_eq!(map.map_block(BlockState(0))?.value(), 0);
        assert_eq!(
            map.map_block(BlockState(MAX_VANILLA_BLOCK_STATE))?.value(),
            MAX_VANILLA_BLOCK_STATE as i32
        );
        assert_eq!(
            map.map_block(BlockState(MAX_VANILLA_BLOCK_STATE + 1)),
            Err(ProjectionError::UnmappedState(BlockState(
                MAX_VANILLA_BLOCK_STATE + 1
            )))
        );
        assert_eq!(map.map_biome(BiomeId(0))?, 0);
        assert_eq!(map.map_biome(BiomeId(66))?, 66);
        assert!(map.map_biome(BiomeId(67)).is_err());

        // Populate > 256 distinct states in section 0 of a 16-section Nether store to force Direct.
        let pos = ChunkPos { x: 1, z: -1 };
        let mut store =
            ChunkStore::new_with_geometry(DimensionGeometry::NETHER, BlockState(0), 1, 4096);
        store.load_chunk(pos).map_err(ProjectionError::World)?;
        for i in 0..320_i32 {
            let x = i % 16;
            let z = (i / 16) % 16;
            let y = i / 256;
            let state = BlockState(((i * 111) % (MAX_VANILLA_BLOCK_STATE as i32 + 1)) as u32);
            store
                .set_block(
                    BlockPos {
                        x: pos.x * 16 + x,
                        y,
                        z: pos.z * 16 + z,
                    },
                    state,
                )
                .map_err(ProjectionError::World)?;
        }
        let mut biomes = vec![[BiomeId(0); SECTION_BIOME_CELLS]; 16];
        for (i, slot) in biomes[0].iter_mut().enumerate() {
            *slot = BiomeId((i % BIOME_COUNT) as u16);
        }
        let projected = project_vanilla_store_sections(&store, pos, &map, &biomes)?;
        assert_eq!(projected.len(), 16);
        assert_eq!(projected[0].base_y, 0);
        assert_eq!(projected[15].base_y, 240);
        assert_eq!(projected[0].blocks.len(), SECTION_CELLS);
        assert_eq!(projected[0].biomes[63], 63);
        Ok(())
    }

    #[test]
    fn lut_override_projection_maps_custom_states_and_biomes() -> Result<(), ProjectionError> {
        let map = VanillaProjectionMap::from_overrides(
            &[(VanillaBlockState(1), 42), (VanillaBlockState(35_722), 77)],
            &[(BiomeId(0), 5), (BiomeId(66), 12)],
        )?;
        assert!(!map.is_identity());
        assert_eq!(map.map_vanilla_block(VanillaBlockState(0))?.value(), 0);
        assert_eq!(map.map_vanilla_block(VanillaBlockState(1))?.value(), 42);
        assert_eq!(
            map.map_vanilla_block(VanillaBlockState(35_722))?.value(),
            77
        );
        assert_eq!(map.map_biome(BiomeId(0))?, 5);
        assert_eq!(map.map_biome(BiomeId(66))?, 12);
        Ok(())
    }
}
