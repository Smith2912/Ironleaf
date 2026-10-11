//! Original one-chunk starter policy, not Java survival or authenticated admission.
//! Caller supplies lawful mappings and asserts default pass-through, fill support,
//! and starter-item placement of the fill state. No registry semantics are inferred.
use crate::{
    actors::ActorState,
    edit_owner::{ChunkEditor, EditError},
    flat_initialization::{FlatContext, MappedFlatError, initialize_mapped_flat_chunk},
    section_projection::StateRegistryMap,
};
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_sim::inventory::{Inventory, InventoryError, ItemId, Stack};
use ironleaf_world::{
    chunk_position,
    flat::{FlatCredits, FlatLimits, FlatSpec},
};

pub const STARTER_ITEMS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurvivalSliceError {
    EmptySlab,
    AliasedStates,
    InvalidContext,
    CoordinateOverflow,
    OutsideChunk,
    OutsideDimension,
    PlacementCapacity,
    Flat(MappedFlatError),
    Inventory(InventoryError),
    Editor(EditError),
}

/// Explicit original boundary policy: reject another chunk or feet/head outside
/// the inclusive dimension interval. This supplies no collision, reach, fractional
/// movement or correction packet. The runtime must call it before publication.
pub fn check_survival_boundary(
    chunk: ChunkPos,
    context: FlatContext,
    feet: BlockPos,
) -> Result<(), SurvivalSliceError> {
    if context.dimension_id < 0 || context.biome_id < 0 || context.minimum_y > context.maximum_y {
        return Err(SurvivalSliceError::InvalidContext);
    }
    for axis in [chunk.x, chunk.z] {
        let base = i64::from(axis) * 16;
        if base < i64::from(i32::MIN) || base + 15 > i64::from(i32::MAX) {
            return Err(SurvivalSliceError::CoordinateOverflow);
        }
    }
    if chunk_position(feet) != chunk {
        return Err(SurvivalSliceError::OutsideChunk);
    }
    let head = feet
        .y
        .checked_add(1)
        .ok_or(SurvivalSliceError::CoordinateOverflow)?;
    if feet.y < context.minimum_y || head > context.maximum_y {
        return Err(SurvivalSliceError::OutsideDimension);
    }
    Ok(())
}

/// Stage a real editor and one actor admission with eight caller-selected items.
/// Exactly one inventory slot and maximum stack count eight are original policy.
/// Spawn is local x/z=8 immediately above a nonempty slab, with two default cells.
/// Both internal states and their projected IDs must differ. No geometry or item
/// rule is authenticated by that distinction; those are explicit host assertions.
/// Eight additional sparse entries must fit the editor's capacity, so the supplied
/// slab cannot consume all placement headroom. All errors preserve caller credits.
pub fn initialize_survival_slice(
    spec: FlatSpec,
    context: FlatContext,
    map: &StateRegistryMap,
    starter_item: ItemId,
    limits: FlatLimits,
    credits: &mut FlatCredits,
) -> Result<(ChunkEditor, ActorState), SurvivalSliceError> {
    if spec.height == 0 {
        return Err(SurvivalSliceError::EmptySlab);
    }
    if spec.default_state == spec.fill_state {
        return Err(SurvivalSliceError::AliasedStates);
    }
    let feet = BlockPos {
        x: i32::try_from(i64::from(spec.position.x) * 16 + 8)
            .map_err(|_| SurvivalSliceError::CoordinateOverflow)?,
        y: spec
            .base_y
            .checked_add(i32::from(spec.height))
            .ok_or(SurvivalSliceError::CoordinateOverflow)?,
        z: i32::try_from(i64::from(spec.position.z) * 16 + 8)
            .map_err(|_| SurvivalSliceError::CoordinateOverflow)?,
    };
    check_survival_boundary(spec.position, context, feet)?;
    let mut staged_credits = *credits;
    let staged = initialize_mapped_flat_chunk(spec, context, map, limits, &mut staged_credits)
        .map_err(SurvivalSliceError::Flat)?;
    if staged.default_id() == staged.fill_id() {
        return Err(SurvivalSliceError::AliasedStates);
    }
    if staged
        .snapshot()
        .entries
        .len()
        .checked_add(STARTER_ITEMS as usize)
        .is_none_or(|entries| entries > limits.maximum_entries)
    {
        return Err(SurvivalSliceError::PlacementCapacity);
    }
    let mut inventory =
        Inventory::new(1, 1, STARTER_ITEMS).map_err(SurvivalSliceError::Inventory)?;
    inventory
        .set_slot(
            0,
            Some(Stack::new(starter_item, STARTER_ITEMS).map_err(SurvivalSliceError::Inventory)?),
        )
        .map_err(SurvivalSliceError::Inventory)?;
    let (output, _, _) = staged.into_parts();
    let editor = ChunkEditor::new(output.snapshot, limits.maximum_entries)
        .map_err(SurvivalSliceError::Editor)?;
    *credits = staged_credits;
    Ok((
        editor,
        ActorState {
            position: feet,
            inventory,
        },
    ))
}
