//! Original bounded resource accounting, not harvest permission, timing,
//! authentication, wire state or publication of the supplied resource owners.
//! A future compositor must bind candidate views to actual staged owner guards.

use crate::edit_owner::ChunkEditor;
use ironleaf_model::BlockState;
use ironleaf_sim::{
    ground_items::{GroundItem, MAXIMUM_DROPPED_ITEMS},
    inventory::{Inventory, ItemId, MAXIMUM_TRANSACTION_SLOTS, Stack},
};
use ironleaf_world::{SnapshotCaptureError, chunk_position};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningResourceProfile {
    material: BlockState,
    resource: ItemId,
    resource_stack_limit: u32,
    tool: ItemId,
    tool_durability: u32,
}
impl MiningResourceProfile {
    pub fn new(
        material: BlockState,
        resource: ItemId,
        resource_stack_limit: u32,
        tool: ItemId,
        tool_durability: u32,
    ) -> Result<Self, MiningResourceError> {
        if resource == tool || resource_stack_limit == 0 || tool_durability == 0 {
            return Err(MiningResourceError::InvalidProfile);
        }
        Ok(Self {
            material,
            resource,
            resource_stack_limit,
            tool,
            tool_durability,
        })
    }
    pub fn material(self) -> BlockState {
        self.material
    }
    pub fn resource(self) -> ItemId {
        self.resource
    }
    pub fn resource_stack_limit(self) -> u32 {
        self.resource_stack_limit
    }
    pub fn tool(self) -> ItemId {
        self.tool
    }
    pub fn tool_durability(self) -> u32 {
        self.tool_durability
    }

    /// Bind a generated regional block to the same finite resource owner.
    pub(crate) fn for_region_target(self, editor: &ChunkEditor, state: BlockState) -> Self {
        self.for_region_target_with_held(editor, state, None)
    }

    /// Bind a generated regional block and optional held region tool to the
    /// same finite resource owner.
    pub(crate) fn for_region_target_with_held(
        self,
        editor: &ChunkEditor,
        state: BlockState,
        held: Option<Stack>,
    ) -> Self {
        use crate::normal_region::{SHORT_GRASS, SURFACE, is_region_breakable, region_tool_spec};
        if self.material == SURFACE
            && editor.entry_ceiling() == crate::edit_owner::FULL_DEPTH_REGION_ENTRIES
            && is_region_breakable(state)
        {
            let mut bound = Self {
                material: state,
                ..self
            };
            if state != SHORT_GRASS
                && let Some(spec) = held.and_then(|stack| region_tool_spec(stack.item()))
            {
                bound.tool = spec.item;
                bound.tool_durability = spec.durability;
            }
            bound
        } else {
            self
        }
    }
}

#[derive(Clone, Copy)]
pub struct ResourceView<'a> {
    pub editor: &'a ChunkEditor,
    pub inventory: &'a Inventory,
    pub cursor: Option<Stack>,
    pub ground: &'a [GroundItem],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningResourceSnapshot {
    pub profile: MiningResourceProfile,
    pub revision: u64,
    pub material_budget: u64,
    pub destroyed_material: u64,
    pub tool_budget: u64,
    pub spent_wear: u64,
    pub broken_tools: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiningResourceError {
    InvalidProfile,
    ProfileMismatch,
    InventoryShape,
    InventoryCountLimit,
    GroundShape,
    GroundChunk,
    DefaultMaterial,
    World(SnapshotCaptureError),
    UnknownItem,
    ResourceWear,
    ResourceCount,
    ToolWear,
    ToolCount,
    ArithmeticOverflow,
    MaterialBudget,
    ToolBudget,
    WearBudget,
    InvalidWearEffect,
    StaleRevision { expected: u64, actual: u64 },
    RevisionOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceEffect {
    Conserve,
    HandBreak,
    ToolBreak {
        spent: u32,
        broke: bool,
    },
    RegionToolBreak {
        spent: u32,
        max_durability: u32,
        broke: bool,
        destroyed_material: bool,
    },
    RegionCraft {
        consumed_materials: u64,
        produced_materials: u64,
        produced_tool_durability: Option<u32>,
    },
}

#[derive(Debug)]
pub struct MiningResources {
    snapshot: MiningResourceSnapshot,
    issued_wear: u64,
    broken_wear: u64,
}

#[derive(Default)]
struct ActualResources {
    material: u64,
    tools: u64,
    remaining_wear: u64,
    retained_damage: u64,
}

fn add(left: u64, right: u64) -> Result<u64, MiningResourceError> {
    left.checked_add(right)
        .ok_or(MiningResourceError::ArithmeticOverflow)
}
fn multiply(left: u64, right: u64) -> Result<u64, MiningResourceError> {
    left.checked_mul(right)
        .ok_or(MiningResourceError::ArithmeticOverflow)
}

fn actual_with_table(
    profile: MiningResourceProfile,
    view: ResourceView<'_>,
    table: &[Option<Stack>],
) -> Result<ActualResources, MiningResourceError> {
    // Reject complete shape bounds before any inventory or ground-item scan.
    if view.inventory.slots().len() > MAXIMUM_TRANSACTION_SLOTS {
        return Err(MiningResourceError::InventoryShape);
    }
    if view.inventory.max_count() != profile.resource_stack_limit {
        return Err(MiningResourceError::InventoryCountLimit);
    }
    if view.ground.len() > MAXIMUM_DROPPED_ITEMS {
        return Err(MiningResourceError::GroundShape);
    }
    if view.editor.default_state() == profile.material {
        return Err(MiningResourceError::DefaultMaterial);
    }
    let world: u64 = if profile.material == crate::normal_region::SURFACE
        && view.editor.entry_ceiling() == crate::edit_owner::FULL_DEPTH_REGION_ENTRIES
    {
        view.editor
            .count_full_depth_region_breakable_entries(view.editor.entry_ceiling())
            .map_err(MiningResourceError::World)?
    } else {
        let mut count = view
            .editor
            .count_state_entries(profile.material, view.editor.entry_ceiling())
            .map_err(MiningResourceError::World)?;
        // A native stone block can become one cobblestone item, and non-stone
        // region terrain removal spends one terrain unit. No saved-world route.
        for state in crate::normal_region::FULL_DEPTH_BREAKABLE_STATES {
            if state != profile.material && profile.for_region_target(view.editor, state) != profile
            {
                let state_count = view
                    .editor
                    .count_state_entries(state, view.editor.entry_ceiling())
                    .map_err(MiningResourceError::World)?;
                count = count
                    .checked_add(state_count)
                    .ok_or(MiningResourceError::ArithmeticOverflow)?;
            }
        }
        u64::try_from(count).map_err(|_| MiningResourceError::ArithmeticOverflow)?
    };
    let mut result = ActualResources {
        material: world,
        ..ActualResources::default()
    };
    if !view.editor.is_streaming_overworld() {
        for item in view.ground {
            if !view.editor.contains_chunk(chunk_position(item.position)) {
                return Err(MiningResourceError::GroundChunk);
            }
        }
    }
    for stack in view
        .inventory
        .slots()
        .iter()
        .copied()
        .chain(table.iter().copied())
        .chain([view.cursor])
        .chain(view.ground.iter().map(|item| Some(item.stack)))
        .flatten()
    {
        if stack.item() == profile.resource
            || (view.editor.is_disposable_region()
                && crate::normal_region::is_region_resource_item(stack.item()))
        {
            if stack.wear().is_some() {
                return Err(MiningResourceError::ResourceWear);
            }
            if stack.count() > profile.resource_stack_limit {
                return Err(MiningResourceError::ResourceCount);
            }
            result.material = add(result.material, u64::from(stack.count()))?;
        } else if stack.item() == profile.tool {
            if stack.count() != 1 {
                return Err(MiningResourceError::ToolCount);
            }
            let wear = stack.wear().ok_or(MiningResourceError::ToolWear)?;
            if wear.maximum() != profile.tool_durability {
                return Err(MiningResourceError::ToolWear);
            }
            result.tools = add(result.tools, 1)?;
            result.remaining_wear = add(
                result.remaining_wear,
                u64::from(wear.maximum() - wear.damage()),
            )?;
            result.retained_damage = add(result.retained_damage, u64::from(wear.damage()))?;
        } else if view.editor.is_disposable_region() {
            let spec = crate::normal_region::region_tool_spec(stack.item())
                .ok_or(MiningResourceError::UnknownItem)?;
            if stack.count() != 1 {
                return Err(MiningResourceError::ToolCount);
            }
            let wear = stack.wear().ok_or(MiningResourceError::ToolWear)?;
            if wear.maximum() != spec.durability {
                return Err(MiningResourceError::ToolWear);
            }
            result.tools = add(result.tools, 1)?;
            result.remaining_wear = add(
                result.remaining_wear,
                u64::from(wear.maximum() - wear.damage()),
            )?;
            result.retained_damage = add(result.retained_damage, u64::from(wear.damage()))?;
        } else {
            return Err(MiningResourceError::UnknownItem);
        }
    }
    Ok(result)
}

fn validate_actual(
    snapshot: MiningResourceSnapshot,
    issued_wear: u64,
    broken_wear: u64,
    actual: ActualResources,
) -> Result<(), MiningResourceError> {
    if add(actual.material, snapshot.destroyed_material)? != snapshot.material_budget {
        return Err(MiningResourceError::MaterialBudget);
    }
    if add(actual.tools, snapshot.broken_tools)? != snapshot.tool_budget {
        return Err(MiningResourceError::ToolBudget);
    }
    if add(actual.remaining_wear, snapshot.spent_wear)? != issued_wear {
        return Err(MiningResourceError::WearBudget);
    }
    // Retained damage and completely spent tools must explain every spent unit.
    if add(actual.retained_damage, broken_wear)? != snapshot.spent_wear {
        return Err(MiningResourceError::WearBudget);
    }
    Ok(())
}

impl MiningResources {
    /// Derive budgets from actual existing custody; this grants no acquisition,
    /// native-upgrade or starter-refill authority.
    pub fn fresh(
        profile: MiningResourceProfile,
        view: ResourceView<'_>,
    ) -> Result<Self, MiningResourceError> {
        let actual = actual_with_table(profile, view, &[])?;
        let issued_wear = add(actual.remaining_wear, actual.retained_damage)?;
        let snapshot = MiningResourceSnapshot {
            profile,
            revision: 0,
            material_budget: actual.material,
            destroyed_material: 0,
            tool_budget: actual.tools,
            spent_wear: actual.retained_damage,
            broken_tools: 0,
        };
        validate_actual(snapshot, issued_wear, 0, actual)?;
        Ok(Self {
            snapshot,
            issued_wear,
            broken_wear: 0,
        })
    }
    pub fn restore(
        profile: MiningResourceProfile,
        snapshot: &MiningResourceSnapshot,
        view: ResourceView<'_>,
    ) -> Result<Self, MiningResourceError> {
        if snapshot.profile != profile {
            return Err(MiningResourceError::ProfileMismatch);
        }
        let issued_wear = multiply(snapshot.tool_budget, u64::from(profile.tool_durability))?;
        let broken_wear = multiply(snapshot.broken_tools, u64::from(profile.tool_durability))?;
        Self::restore_with_wear(profile, snapshot, issued_wear, broken_wear, view)
    }
    pub fn restore_with_wear(
        profile: MiningResourceProfile,
        snapshot: &MiningResourceSnapshot,
        issued_wear: u64,
        broken_wear: u64,
        view: ResourceView<'_>,
    ) -> Result<Self, MiningResourceError> {
        if snapshot.profile != profile {
            return Err(MiningResourceError::ProfileMismatch);
        }
        let actual = actual_with_table(profile, view, &[])?;
        validate_actual(*snapshot, issued_wear, broken_wear, actual)?;
        Ok(Self {
            snapshot: *snapshot,
            issued_wear,
            broken_wear,
        })
    }
    pub fn issued_wear(&self) -> u64 {
        self.issued_wear
    }
    pub fn broken_wear(&self) -> u64 {
        self.broken_wear
    }
    pub fn snapshot(&self) -> MiningResourceSnapshot {
        self.snapshot
    }
    pub fn revision(&self) -> u64 {
        self.snapshot.revision
    }
    pub fn validate(&self, view: ResourceView<'_>) -> Result<(), MiningResourceError> {
        self.validate_with_table(view, &[])
    }
    pub(crate) fn validate_with_table(
        &self,
        view: ResourceView<'_>,
        table: &[Option<Stack>],
    ) -> Result<(), MiningResourceError> {
        let actual = actual_with_table(self.snapshot.profile, view, table)?;
        validate_actual(self.snapshot, self.issued_wear, self.broken_wear, actual)
    }
    /// Only ledger custody is borrowed. The composing caller must retain its
    /// actual candidate owners unchanged until they commit with this guard.
    pub fn prepare_transition(
        &mut self,
        expected_revision: u64,
        effect: ResourceEffect,
        candidate_view: ResourceView<'_>,
    ) -> Result<PreparedResourceTransition<'_>, MiningResourceError> {
        self.prepare_transition_with_table(expected_revision, effect, candidate_view, &[])
    }
    pub(crate) fn prepare_transition_with_table(
        &mut self,
        expected_revision: u64,
        effect: ResourceEffect,
        candidate_view: ResourceView<'_>,
        table: &[Option<Stack>],
    ) -> Result<PreparedResourceTransition<'_>, MiningResourceError> {
        if expected_revision != self.snapshot.revision {
            return Err(MiningResourceError::StaleRevision {
                expected: expected_revision,
                actual: self.snapshot.revision,
            });
        }
        let mut candidate = self.snapshot;
        let mut issued_wear = self.issued_wear;
        let mut broken_wear = self.broken_wear;
        candidate.revision = candidate
            .revision
            .checked_add(1)
            .ok_or(MiningResourceError::RevisionOverflow)?;
        match effect {
            ResourceEffect::Conserve => {}
            ResourceEffect::HandBreak => {
                candidate.destroyed_material = add(candidate.destroyed_material, 1)?;
            }
            ResourceEffect::ToolBreak { spent, broke } => {
                if spent == 0 || spent > candidate.profile.tool_durability {
                    return Err(MiningResourceError::InvalidWearEffect);
                }
                candidate.spent_wear = add(candidate.spent_wear, u64::from(spent))?;
                if broke {
                    candidate.broken_tools = add(candidate.broken_tools, 1)?;
                    broken_wear = add(broken_wear, u64::from(candidate.profile.tool_durability))?;
                }
            }
            ResourceEffect::RegionToolBreak {
                spent,
                max_durability,
                broke,
                destroyed_material,
            } => {
                if max_durability == 0 || spent == 0 || spent > max_durability {
                    return Err(MiningResourceError::InvalidWearEffect);
                }
                candidate.spent_wear = add(candidate.spent_wear, u64::from(spent))?;
                if broke {
                    candidate.broken_tools = add(candidate.broken_tools, 1)?;
                    broken_wear = add(broken_wear, u64::from(max_durability))?;
                }
                if destroyed_material {
                    candidate.destroyed_material = add(candidate.destroyed_material, 1)?;
                }
            }
            ResourceEffect::RegionCraft {
                consumed_materials,
                produced_materials,
                produced_tool_durability,
            } => {
                let remaining = candidate
                    .material_budget
                    .checked_sub(consumed_materials)
                    .ok_or(MiningResourceError::MaterialBudget)?;
                candidate.material_budget = add(remaining, produced_materials)?;
                if let Some(durability) = produced_tool_durability {
                    if durability == 0 {
                        return Err(MiningResourceError::InvalidWearEffect);
                    }
                    candidate.tool_budget = add(candidate.tool_budget, 1)?;
                    issued_wear = add(issued_wear, u64::from(durability))?;
                }
            }
        }
        let actual = actual_with_table(candidate.profile, candidate_view, table)?;
        validate_actual(candidate, issued_wear, broken_wear, actual)?;
        Ok(PreparedResourceTransition {
            owner: self,
            candidate,
            issued_wear,
            broken_wear,
        })
    }

    /// Rebalance the total material budget when streaming chunks unload (`removed`)
    /// and new chunks enter (`added`), keeping `material_budget == actual + destroyed`.
    pub fn rebalance_streamed_chunks(
        &mut self,
        removed: u64,
        added: u64,
    ) -> Result<(), MiningResourceError> {
        let remaining = self
            .snapshot
            .material_budget
            .checked_sub(removed)
            .ok_or(MiningResourceError::MaterialBudget)?;
        self.snapshot.material_budget = add(remaining, added)?;
        Ok(())
    }
}

#[must_use = "commit with the actual resource-owner guards or drop accounting unchanged"]
#[derive(Debug)]
pub struct PreparedResourceTransition<'a> {
    owner: &'a mut MiningResources,
    candidate: MiningResourceSnapshot,
    issued_wear: u64,
    broken_wear: u64,
}
impl PreparedResourceTransition<'_> {
    pub fn preview(&self) -> MiningResourceSnapshot {
        self.candidate
    }
    pub fn commit(self) -> MiningResourceSnapshot {
        self.owner.snapshot = self.candidate;
        self.owner.issued_wear = self.issued_wear;
        self.owner.broken_wear = self.broken_wear;
        self.candidate
    }
}
