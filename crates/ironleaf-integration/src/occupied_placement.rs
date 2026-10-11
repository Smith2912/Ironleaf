//! Original host-body occupancy joined to prepared item/world placement.
use crate::{
    actors::Actors,
    bindings::Bindings,
    block_selection::ShapeCatalog,
    item_placement::{
        ItemPlacementError, ItemPlacementFailure, ItemPlacementIntent, ItemPlacementPolicy,
        ItemPlacementProposal, ItemPlacementReport, ItemPlacementWork, propose_item_placement,
    },
    occupancy::{
        BodyCatalog, OccupancyCredits, OccupancyError, OccupancyLimits, TouchPolicy,
        inspect_occupancy,
    },
    resident_interactions::ResidentInteractions,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupiedPlacementPolicy {
    pub item: ItemPlacementPolicy,
    pub touch: TouchPolicy,
    pub limits: OccupancyLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupiedPlacementWork {
    pub item: ItemPlacementWork,
    pub occupancy: OccupancyCredits,
}
#[derive(Debug)]
pub enum OccupiedPlacementError {
    Item(ItemPlacementError),
    Occupancy(OccupancyError),
    ActorChanged { expected: u64, actual: u64 },
    WorldChanged { expected: u64, actual: u64 },
}
#[must_use = "apply explicitly or discard the readonly occupancy proposal"]
#[derive(Debug)]
pub struct OccupiedPlacementProposal<'a> {
    item: ItemPlacementProposal<'a>,
    catalog: &'a ShapeCatalog,
    bodies: &'a BodyCatalog,
    policy: OccupiedPlacementPolicy,
    actor_revision: u64,
    world_step: u64,
}
#[must_use = "recover the rejected occupancy proposal for explicit retry or discard"]
#[derive(Debug)]
pub struct OccupiedPlacementFailure<'a> {
    pub proposal: OccupiedPlacementProposal<'a>,
    pub error: OccupiedPlacementError,
}

// Inputs are distinct trusted owners, immutable geometry, policy and work accounts.
#[allow(clippy::too_many_arguments)]
pub fn propose_occupied_placement<'a>(
    actors: &Actors,
    bindings: &Bindings,
    interactions: &ResidentInteractions,
    catalog: &'a ShapeCatalog,
    bodies: &'a BodyCatalog,
    policy: OccupiedPlacementPolicy,
    intent: ItemPlacementIntent,
    work: &mut OccupiedPlacementWork,
) -> Result<OccupiedPlacementProposal<'a>, OccupiedPlacementError> {
    let item = propose_item_placement(
        actors,
        bindings,
        interactions,
        catalog,
        policy.item,
        intent,
        &mut work.item,
    )
    .map_err(OccupiedPlacementError::Item)?;
    let report = inspect_occupancy(
        actors,
        bodies,
        catalog,
        item.target(),
        policy.item.placement.replacement_state,
        policy.touch,
        policy.limits,
        &mut work.occupancy,
    )
    .map_err(OccupiedPlacementError::Occupancy)?;
    Ok(OccupiedPlacementProposal {
        item,
        catalog,
        bodies,
        policy,
        actor_revision: report.actor_change_revision,
        world_step: interactions.session().step(),
    })
}

impl<'a> OccupiedPlacementProposal<'a> {
    pub fn target(&self) -> ironleaf_model::BlockPos {
        self.item.target()
    }
    pub fn actor_change_revision(&self) -> u64 {
        self.actor_revision
    }
    pub fn world_step(&self) -> u64 {
        self.world_step
    }

    // Bounded inline custody avoids a fallible allocation to return a rejection.
    #[allow(clippy::result_large_err)]
    pub fn apply(
        self,
        actors: &mut Actors,
        bindings: &Bindings,
        interactions: &mut ResidentInteractions,
        work: &mut OccupiedPlacementWork,
    ) -> Result<ItemPlacementReport, OccupiedPlacementFailure<'a>> {
        if let Err(error) = self.revalidate(actors, interactions, &mut work.occupancy) {
            return Err(OccupiedPlacementFailure {
                proposal: self,
                error,
            });
        }
        // Reuse the joint guard path, retaining all evidence on its preparation errors.
        // No occupancy check or fallible work follows its successful live commit.
        let Self {
            item,
            catalog,
            bodies,
            policy,
            actor_revision,
            world_step,
        } = self;
        match item.apply(actors, bindings, interactions, &mut work.item) {
            Ok(report) => Ok(report),
            Err(ItemPlacementFailure {
                proposal: item,
                error,
            }) => Err(OccupiedPlacementFailure {
                proposal: Self {
                    item,
                    catalog,
                    bodies,
                    policy,
                    actor_revision,
                    world_step,
                },
                error: OccupiedPlacementError::Item(error),
            }),
        }
    }
    fn revalidate(
        &self,
        actors: &Actors,
        interactions: &ResidentInteractions,
        credits: &mut OccupancyCredits,
    ) -> Result<(), OccupiedPlacementError> {
        let actual = actors.change_revision();
        if actual != self.actor_revision {
            return Err(OccupiedPlacementError::ActorChanged {
                expected: self.actor_revision,
                actual,
            });
        }
        let actual = interactions.session().step();
        if actual != self.world_step {
            return Err(OccupiedPlacementError::WorldChanged {
                expected: self.world_step,
                actual,
            });
        }
        inspect_occupancy(
            actors,
            self.bodies,
            self.catalog,
            self.item.target(),
            self.policy.item.placement.replacement_state,
            self.policy.touch,
            self.policy.limits,
            credits,
        )
        .map_err(OccupiedPlacementError::Occupancy)?;
        Ok(())
    }
}
