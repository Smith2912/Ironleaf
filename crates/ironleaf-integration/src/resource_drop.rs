//! Original paired voluntary extraction and stationary ground custody.
//! The finite pickup delay is not a throw-physics or native-admission claim.
use super::*;
use crate::{
    actors::PreparedActorExtraction,
    mining_resources::{
        MiningResourceError, PreparedResourceTransition, ResourceEffect, ResourceView,
    },
};
use ironleaf_sim::{
    ground_items::{GroundChange, GroundItem, PreparedGroundChange},
    inventory::{InventoryExtraction, InventorySource},
};

const VOLUNTARY_PICKUP_DELAY: u64 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceDropIntent {
    pub actor_revision: u64,
    pub menu_revision: u64,
    pub ground_revision: u64,
    pub resource_revision: u64,
    pub source: InventorySource,
    pub expected_stack: Stack,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceDropReport {
    pub inventory: ActorInventoryReport,
    pub item: GroundItem,
}

#[must_use = "admit the complete extraction/spawn output before committing any custody"]
pub struct PreparedResourceDrop<'a> {
    extraction: PreparedActorExtraction<'a>,
    ground: PreparedGroundChange<'a>,
    ledger: PreparedResourceTransition<'a>,
    _world: &'a ChunkEditor,
    actions: &'a mut u32,
    next_actions: u32,
    item: GroundItem,
}

impl PreparedResourceDrop<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.extraction.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.extraction.cursor()
    }
    pub fn item(&self) -> GroundItem {
        self.item
    }
    pub fn menu_revision(&self) -> u64 {
        self.extraction.menu_revision()
    }
    pub fn actor_revision(&self) -> u64 {
        self.extraction.actor_revision()
    }
    /// No allocation, callback or fallible work remains after publication starts.
    pub fn commit(self) -> ResourceDropReport {
        let report = self.extraction.commit();
        self.ground.commit();
        self.ledger.commit();
        *self.actions = self.next_actions;
        ResourceDropReport {
            inventory: report.inventory,
            item: self.item,
        }
    }
}

impl FractionalSurvival {
    /// Capture current source identity and revisions without cloning a snapshot.
    pub fn drop_intent(
        &self,
        source: InventorySource,
        count: u32,
    ) -> Result<ResourceDropIntent, FractionalError> {
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let actor = self.actor().map_err(FractionalError::Actor)?;
        let stack = match source {
            InventorySource::Slot(slot) => {
                if self.inventory_layout.role(slot).is_none() {
                    return Err(FractionalError::InventoryTransaction(
                        InventoryTransactionError::UnsupportedSlot,
                    ));
                }
                actor.inventory.slots().get(slot).copied().flatten()
            }
            InventorySource::Cursor => self.inventory_session.cursor(),
        }
        .ok_or(FractionalError::InventoryTransaction(
            InventoryTransactionError::EmptyExtractionSource,
        ))?;
        if count == 0 || count > stack.count() {
            return Err(FractionalError::InventoryTransaction(
                InventoryTransactionError::InvalidExtractionCount {
                    requested: count,
                    available: stack.count(),
                },
            ));
        }
        Ok(ResourceDropIntent {
            actor_revision: actor.revision,
            menu_revision: self.inventory_session.revision(),
            ground_revision: resource.ground.revision(),
            resource_revision: resource.ledger.revision(),
            source,
            expected_stack: stack,
            count,
        })
    }

    /// Stage extraction, destination and conservation under one exclusive owner.
    /// Floor of the actual authoritative position is an explicit stationary
    /// anchor policy, not the reference eye-relative moving-item position.
    pub fn prepare_resource_drop(
        &mut self,
        intent: ResourceDropIntent,
    ) -> Result<PreparedResourceDrop<'_>, FractionalError> {
        self.revision(intent.actor_revision)?;
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(FractionalError::ActionLimit)?;
        let anchor = self.cell(self.position)?;
        let resource = self
            .resources
            .as_mut()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let actor = self
            .actors
            .view(self.handle)
            .map_err(FractionalError::Actor)?;
        let table_cells: [Option<Stack>; 9] = resource
            .region_table
            .as_ref()
            .map_or([None; 9], |table| *table.cells.cells());
        let table_slice = if resource.region_table.is_some() {
            &table_cells[..]
        } else {
            &[]
        };
        resource
            .ledger
            .validate_with_table(
                ResourceView {
                    editor: &self.editor,
                    inventory: actor.inventory,
                    cursor: self.inventory_session.cursor(),
                    ground: resource.ground.items(),
                },
                table_slice,
            )
            .map_err(FractionalError::Resource)?;
        if intent.resource_revision != resource.ledger.revision() {
            return Err(FractionalError::Resource(
                MiningResourceError::StaleRevision {
                    expected: intent.resource_revision,
                    actual: resource.ledger.revision(),
                },
            ));
        }
        let extraction = self
            .actors
            .prepare_extraction(
                self.handle,
                intent.actor_revision,
                &mut self.inventory_session,
                InventoryExtraction {
                    source: intent.source,
                    expected_stack: intent.expected_stack,
                    count: intent.count,
                },
                self.inventory_layout,
                intent.menu_revision,
                resource.config.harvest().maximum_staged_slots,
            )
            .map_err(|error| match error {
                ActorInventoryError::Actor(error) => FractionalError::Actor(error),
                ActorInventoryError::Transaction(error) => {
                    FractionalError::InventoryTransaction(error)
                }
            })?;
        let ground = resource
            .ground
            .prepare_spawn(
                intent.ground_revision,
                anchor,
                extraction.removed(),
                VOLUNTARY_PICKUP_DELAY,
            )
            .map_err(FractionalError::Ground)?;
        let item = match ground.change() {
            GroundChange::Spawned(item) => item,
            GroundChange::Taken { .. } => return Err(FractionalError::Unsupported),
        };
        let ledger = resource
            .ledger
            .prepare_transition_with_table(
                intent.resource_revision,
                ResourceEffect::Conserve,
                ResourceView {
                    editor: &self.editor,
                    inventory: extraction.inventory(),
                    cursor: extraction.cursor(),
                    ground: ground.preview(),
                },
                table_slice,
            )
            .map_err(FractionalError::Resource)?;
        Ok(PreparedResourceDrop {
            extraction,
            ground,
            ledger,
            _world: &self.editor,
            actions: &mut self.actions,
            next_actions,
            item,
        })
    }
}
