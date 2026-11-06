//! Private finite projection with explicit, structurally checked declarations.
//! Wire IDs alone do not establish reference qualification, authentication,
//! admission, persistence or permission to send packets.
use ironleaf_java::gameplay_inventory::{InventoryStack, MAXIMUM_STACK_COUNT};
use ironleaf_sim::inventory::Stack;
use ironleaf_storage::shared_alpha_record::SurvivalProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedProjectionError {
    Profile,
    WireId,
    UnknownItem,
    Count,
    Wear,
}

/// Immutable per-owner copy of the profile parts that determine item projection.
/// Never admit or refresh this value from an individual client action.
#[derive(Clone, Copy)]
pub(crate) struct SharedPeerProfile {
    binding: [u8; 16],
    model_items: [u32; 7],
    wire_items: [i32; 7],
    tool_durability: [u32; 2],
    stack_limit: u32,
}
impl SharedPeerProfile {
    pub(crate) fn new(
        profile: &SurvivalProfile,
        wire_items: [i32; 7],
    ) -> Result<Self, SharedProjectionError> {
        if profile.binding == [0; 16]
            || !(4..=u32::from(MAXIMUM_STACK_COUNT)).contains(&profile.stack_limit)
            || profile
                .items
                .iter()
                .enumerate()
                .any(|(i, id)| profile.items[..i].contains(id))
            || profile
                .tool_durability
                .iter()
                .any(|&n| n == 0 || n > i32::MAX as u32 + 1)
        {
            return Err(SharedProjectionError::Profile);
        }
        if wire_items
            .iter()
            .enumerate()
            .any(|(i, id)| *id < 0 || wire_items[..i].contains(id))
        {
            return Err(SharedProjectionError::WireId);
        }
        Ok(Self {
            binding: profile.binding,
            model_items: profile.items,
            wire_items,
            tool_durability: profile.tool_durability,
            stack_limit: profile.stack_limit,
        })
    }
    /// Compare the fields this projection actually binds, not registry identity.
    pub(crate) fn wire_items(&self) -> [i32; 7] {
        self.wire_items
    }
    pub(crate) fn matches_profile(&self, profile: &SurvivalProfile) -> bool {
        self.binding == profile.binding
            && self.model_items == profile.items
            && self.tool_durability == profile.tool_durability
            && self.stack_limit == profile.stack_limit
    }
    pub(crate) fn project(
        &self,
        value: Option<Stack>,
    ) -> Result<Option<InventoryStack>, SharedProjectionError> {
        let Some(stack) = value else {
            return Ok(None);
        };
        let index = self
            .model_items
            .iter()
            .position(|id| *id == stack.item().0)
            .ok_or(SharedProjectionError::UnknownItem)?;
        if stack.count() == 0
            || stack.count() > self.stack_limit
            || stack.count() > u32::from(MAXIMUM_STACK_COUNT)
        {
            return Err(SharedProjectionError::Count);
        }
        let damage = if index < 5 {
            if stack.wear().is_some() {
                return Err(SharedProjectionError::Wear);
            }
            None
        } else {
            if stack.count() != 1 {
                return Err(SharedProjectionError::Count);
            }
            let wear = stack.wear().ok_or(SharedProjectionError::Wear)?;
            if wear.maximum() != self.tool_durability[index - 5] || wear.damage() > i32::MAX as u32
            {
                return Err(SharedProjectionError::Wear);
            }
            (wear.damage() != 0).then_some(wear.damage())
        };
        Ok(Some(InventoryStack {
            count: stack.count() as u8,
            item_id: self.wire_items[index],
            damage,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::BlockState;
    use ironleaf_sim::inventory::{ItemId, ToolWear};
    fn profile() -> SurvivalProfile {
        SurvivalProfile {
            binding: [1; 16],
            items: [10, 11, 12, 13, 14, 15, 16],
            states: [
                BlockState(0),
                BlockState(1),
                BlockState(2),
                BlockState(3),
                BlockState(4),
                BlockState(5),
            ],
            tool_durability: [60, 131],
            stack_limit: 64,
            protected: vec![],
        }
    }
    #[test]
    fn explicit_synthetic_map_covers_all_items_and_wear() -> Result<(), String> {
        let p = profile();
        let projection = SharedPeerProfile::new(&p, [21, 22, 23, 24, 25, 26, 27])
            .map_err(|e| format!("{e:?}"))?;
        assert!(projection.matches_profile(&p));
        assert_eq!(projection.project(None), Ok(None));
        for (index, id) in p.items[..5].iter().enumerate() {
            let stack = Stack::new(ItemId(*id), 3).map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                projection.project(Some(stack)),
                Ok(Some(InventoryStack {
                    count: 3,
                    item_id: 21 + index as i32,
                    damage: None
                }))
            );
        }
        for index in 0..2 {
            let wear = ToolWear::new(2, p.tool_durability[index]).map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                projection.project(Some(Stack::tool(ItemId(p.items[5 + index]), wear))),
                Ok(Some(InventoryStack {
                    count: 1,
                    item_id: 26 + index as i32,
                    damage: Some(2)
                }))
            );
        }
        Ok(())
    }
    #[test]
    fn profile_aliases_and_unrepresentable_stacks_refuse() -> Result<(), String> {
        let p = profile();
        assert!(matches!(
            SharedPeerProfile::new(&p, [1, 1, 2, 3, 4, 5, 6]),
            Err(SharedProjectionError::WireId)
        ));
        assert!(matches!(
            SharedPeerProfile::new(&p, [-1, 1, 2, 3, 4, 5, 6]),
            Err(SharedProjectionError::WireId)
        ));
        let projection =
            SharedPeerProfile::new(&p, [1, 2, 3, 4, 5, 6, 7]).map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            projection.project(Some(
                Stack::new(ItemId(99), 1).map_err(|e| format!("{e:?}"))?
            )),
            Err(SharedProjectionError::UnknownItem)
        );
        assert_eq!(
            projection.project(Some(
                Stack::new(ItemId(10), 65).map_err(|e| format!("{e:?}"))?
            )),
            Err(SharedProjectionError::Count)
        );
        assert_eq!(
            projection.project(Some(
                Stack::new(ItemId(15), 1).map_err(|e| format!("{e:?}"))?
            )),
            Err(SharedProjectionError::Wear)
        );
        let wrong = ToolWear::new(1, 61).map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            projection.project(Some(Stack::tool(ItemId(15), wrong))),
            Err(SharedProjectionError::Wear)
        );
        let mut changed = profile();
        changed.stack_limit = 32;
        assert!(!projection.matches_profile(&changed));
        Ok(())
    }
}
