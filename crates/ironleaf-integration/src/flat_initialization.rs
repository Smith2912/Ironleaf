//! Bounded original slab staging with explicit opaque caller mappings and context.
//! No registry membership, biome storage, wire format or world-owner admission.
use crate::section_projection::{ProjectedStateId, StateRegistryMap};
use ironleaf_model::BlockState;
use ironleaf_world::{
    ChunkSnapshot,
    flat::{FlatCredits, FlatError, FlatLimits, FlatOutput, FlatSpec, initialize_flat_chunk},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatContext {
    pub dimension_id: i32,
    pub biome_id: i32,
    /// Inclusive caller-defined vertical interval.
    pub minimum_y: i32,
    pub maximum_y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappedFlatError {
    InvalidContext,
    OutsideDimension,
    UnmappedState(BlockState),
    Flat(FlatError),
}

/// Owns the staged slab and retains its validated context and immutable map.
#[derive(Debug)]
pub struct MappedFlatSnapshot<'a> {
    output: FlatOutput,
    context: FlatContext,
    map: &'a StateRegistryMap,
    default_id: ProjectedStateId,
    fill_id: ProjectedStateId,
}
impl<'a> MappedFlatSnapshot<'a> {
    pub fn snapshot(&self) -> &ChunkSnapshot {
        &self.output.snapshot
    }
    pub fn context(&self) -> FlatContext {
        self.context
    }
    pub fn cells(&self) -> usize {
        self.output.cells
    }
    pub fn default_id(&self) -> ProjectedStateId {
        self.default_id
    }
    pub fn fill_id(&self) -> ProjectedStateId {
        self.fill_id
    }
    /// Transfers snapshot, context and mapping custody together without admission.
    pub fn into_parts(self) -> (FlatOutput, FlatContext, &'a StateRegistryMap) {
        (self.output, self.context, self.map)
    }
}

/// Validate context and both mappings before atomic slab staging and credit debit.
/// Two fixed lookups inspect at most 8192 map entries (4096 per lookup), even for
/// zero height or aliases. No separate caller mapping-work credit is required.
/// Every returned error preserves credits; no I/O or world owner is involved.
pub fn initialize_mapped_flat_chunk<'a>(
    spec: FlatSpec,
    context: FlatContext,
    map: &'a StateRegistryMap,
    limits: FlatLimits,
    credits: &mut FlatCredits,
) -> Result<MappedFlatSnapshot<'a>, MappedFlatError> {
    if context.dimension_id < 0 || context.biome_id < 0 || context.minimum_y > context.maximum_y {
        return Err(MappedFlatError::InvalidContext);
    }
    if spec.height > 16 {
        return Err(MappedFlatError::Flat(FlatError::InvalidHeight));
    }
    let last_y = if spec.height == 0 {
        spec.base_y
    } else {
        spec.base_y
            .checked_add(i32::from(spec.height) - 1)
            .ok_or(MappedFlatError::Flat(FlatError::CoordinateOverflow))?
    };
    // An empty slab still requires a meaningful in-dimension base anchor.
    if spec.base_y < context.minimum_y || last_y > context.maximum_y {
        return Err(MappedFlatError::OutsideDimension);
    }
    let default_id = map
        .get(spec.default_state)
        .ok_or(MappedFlatError::UnmappedState(spec.default_state))?;
    let fill_id = map
        .get(spec.fill_state)
        .ok_or(MappedFlatError::UnmappedState(spec.fill_state))?;
    let output = initialize_flat_chunk(spec, limits, credits).map_err(MappedFlatError::Flat)?;
    Ok(MappedFlatSnapshot {
        output,
        context,
        map,
        default_id,
        fill_id,
    })
}
