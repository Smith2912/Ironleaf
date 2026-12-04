//! Paired resource snapshots for coherent terminal handback. These values confer
//! neither authenticated identity, native admission nor elapsed mining progress.
use crate::{
    edit_owner::ChunkEditor,
    mining_resources::{
        MiningResourceError, MiningResourceProfile, MiningResourceSnapshot, MiningResources,
        ResourceView,
    },
};
use ironleaf_sim::{
    ground_items::{GroundItemError, GroundItems, GroundItemsSnapshot},
    inventory::{Inventory, Stack},
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceSessionSnapshot {
    pub ground: GroundItemsSnapshot,
    pub ledger: MiningResourceSnapshot,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceCustodyError {
    Ground(GroundItemError),
    Ledger(MiningResourceError),
}
impl ResourceSessionSnapshot {
    /// Capture fallible ground storage before any live owner is retired.
    pub fn capture(
        ground: &GroundItems,
        ledger: &MiningResources,
    ) -> Result<Self, ResourceCustodyError> {
        Ok(Self {
            ground: ground
                .try_snapshot()
                .map_err(ResourceCustodyError::Ground)?,
            ledger: ledger.snapshot(),
        })
    }
    /// Caller binds explicit capacity limits and the complete world/item view.
    /// Restoring saved custody never derives a fresh budget or resets the clock.
    pub fn restore_owners(
        &self,
        editor: &ChunkEditor,
        inventory: &Inventory,
        cursor: Option<Stack>,
        expected_profile: MiningResourceProfile,
        maximum_items: usize,
        maximum_total_count: u64,
    ) -> Result<(GroundItems, MiningResources), ResourceCustodyError> {
        if self.ledger.profile != expected_profile {
            return Err(ResourceCustodyError::Ledger(
                MiningResourceError::ProfileMismatch,
            ));
        }
        let ground = GroundItems::from_snapshot(&self.ground, maximum_items, maximum_total_count)
            .map_err(ResourceCustodyError::Ground)?;
        let ledger = MiningResources::restore(
            expected_profile,
            &self.ledger,
            ResourceView {
                editor,
                inventory,
                cursor,
                ground: ground.items(),
            },
        )
        .map_err(ResourceCustodyError::Ledger)?;
        Ok((ground, ledger))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore_owners_with_wear(
        &self,
        editor: &ChunkEditor,
        inventory: &Inventory,
        cursor: Option<Stack>,
        expected_profile: MiningResourceProfile,
        maximum_items: usize,
        maximum_total_count: u64,
        issued_wear: u64,
        broken_wear: u64,
    ) -> Result<(GroundItems, MiningResources), ResourceCustodyError> {
        if self.ledger.profile != expected_profile {
            return Err(ResourceCustodyError::Ledger(
                MiningResourceError::ProfileMismatch,
            ));
        }
        let ground = GroundItems::from_snapshot(&self.ground, maximum_items, maximum_total_count)
            .map_err(ResourceCustodyError::Ground)?;
        let ledger = MiningResources::restore_with_wear(
            expected_profile,
            &self.ledger,
            issued_wear,
            broken_wear,
            ResourceView {
                editor,
                inventory,
                cursor,
                ground: ground.items(),
            },
        )
        .map_err(ResourceCustodyError::Ledger)?;
        Ok((ground, ledger))
    }
}
