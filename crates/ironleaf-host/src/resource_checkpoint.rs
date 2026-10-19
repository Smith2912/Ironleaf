//! Explicit storage DTO conversion. No fresh resource budgets, admission or
//! authentication are inferred from a saved resource section.
use crate::session_custody::CustodyError;
use ironleaf_integration::{
    mining_resources::{MiningResourceProfile, MiningResourceSnapshot},
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_sim::{
    ground_items::{GroundItem, GroundItemsSnapshot},
    inventory::{ItemId, Stack, ToolWear},
};
use ironleaf_storage::{
    actors::{StoredStack, StoredToolWear},
    resources::{
        StoredGroundItem, StoredGroundState, StoredResourceLedger, StoredResourceProfile,
        StoredResources,
    },
};

pub(crate) fn retained_stack(value: StoredStack) -> Result<Stack, CustodyError> {
    match value.wear {
        Some(wear) => {
            if value.count != 1 {
                return Err(CustodyError::ItemPolicy);
            }
            Ok(Stack::tool(
                ItemId(value.item),
                ToolWear::new(wear.damage, wear.maximum).map_err(|_| CustodyError::ItemPolicy)?,
            ))
        }
        None => Stack::new(ItemId(value.item), value.count).map_err(|_| CustodyError::ItemPolicy),
    }
}
pub(crate) fn capture_resources(
    value: &ResourceSessionSnapshot,
) -> Result<StoredResources, CustodyError> {
    if value.ground.entries.len() > 256 {
        return Err(CustodyError::Shape);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(value.ground.entries.len())
        .map_err(|_| CustodyError::Allocation)?;
    for item in &value.ground.entries {
        entries.push(StoredGroundItem {
            id: item.id,
            position: item.position,
            stack: StoredStack {
                item: item.stack.item().0,
                count: item.stack.count(),
                wear: item.stack.wear().map(|wear| StoredToolWear {
                    damage: wear.damage(),
                    maximum: wear.maximum(),
                }),
            },
            available_at: item.available_at,
        });
    }
    let profile = value.ledger.profile;
    Ok(StoredResources {
        profile: StoredResourceProfile {
            material: profile.material(),
            resource: profile.resource().0,
            resource_stack_limit: profile.resource_stack_limit(),
            tool: profile.tool().0,
            tool_durability: profile.tool_durability(),
        },
        ledger: StoredResourceLedger {
            revision: value.ledger.revision,
            material_budget: value.ledger.material_budget,
            destroyed_material: value.ledger.destroyed_material,
            tool_budget: value.ledger.tool_budget,
            spent_wear: value.ledger.spent_wear,
            broken_tools: value.ledger.broken_tools,
        },
        ground: StoredGroundState {
            revision: value.ground.revision,
            tick: value.ground.tick,
            next_id: value.ground.next_id,
            entries,
        },
    })
}
pub(crate) fn retained_resources(
    value: &StoredResources,
) -> Result<ResourceSessionSnapshot, CustodyError> {
    if value.ground.entries.len() > 256 {
        return Err(CustodyError::Shape);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(value.ground.entries.len())
        .map_err(|_| CustodyError::Allocation)?;
    for item in &value.ground.entries {
        entries.push(GroundItem {
            id: item.id,
            position: item.position,
            stack: retained_stack(item.stack)?,
            available_at: item.available_at,
        });
    }
    let profile = MiningResourceProfile::new(
        value.profile.material,
        ItemId(value.profile.resource),
        value.profile.resource_stack_limit,
        ItemId(value.profile.tool),
        value.profile.tool_durability,
    )
    .map_err(|_| CustodyError::ItemPolicy)?;
    Ok(ResourceSessionSnapshot {
        ground: GroundItemsSnapshot {
            revision: value.ground.revision,
            tick: value.ground.tick,
            next_id: value.ground.next_id,
            entries,
        },
        ledger: MiningResourceSnapshot {
            profile,
            revision: value.ledger.revision,
            material_budget: value.ledger.material_budget,
            destroyed_material: value.ledger.destroyed_material,
            tool_budget: value.ledger.tool_budget,
            spent_wear: value.ledger.spent_wear,
            broken_tools: value.ledger.broken_tools,
        },
    })
}
