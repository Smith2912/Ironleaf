//! Original host-policy placement after resident selection; no game packet mapping.
use crate::{
    actors::{ActorError, ActorHandle, Actors},
    bindings::{BindingError, BindingToken, Bindings},
    block_selection::{
        DeltaTicks, Face, SelectionCredits, SelectionError, SelectionHit, SelectionLimits,
        ShapeCatalog, TICKS_PER_CELL, select_resident,
    },
    bound_block_intents::BlockReachPolicy,
    resident_interactions::{InteractionError, ResidentInteractions},
    session::SessionCommandResult,
};
use ironleaf_model::{BlockPos, BlockState, WorldError};
use ironleaf_sim::BlockCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacementIntent {
    pub token: BindingToken,
    pub expected_actor_revision: u64,
    pub delta: DeltaTicks,
}
/// Trusted host policy and admitted catalog are never supplied by intent bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacementPolicy {
    pub selection: SelectionLimits,
    pub reach: BlockReachPolicy,
    pub replaceable_state: BlockState,
    pub replacement_state: BlockState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacementCredits {
    pub actor_queries: usize,
    pub target_queries: usize,
    pub actions: usize,
}
#[derive(Debug)]
pub enum PlacementError {
    WorkLimit,
    Binding(BindingError),
    Actor(ActorError),
    ActorUnavailable(WorldError),
    OutOfReach,
    Selection(SelectionError),
    NoHit,
    OriginInside,
    Boundary,
    TargetUnavailable(WorldError),
    NotReplaceable { actual: BlockState },
    WrongWorldOwner,
    ActorMoved,
    SelectionChanged,
    Interaction(InteractionError),
}
#[must_use = "explicitly apply or discard this readonly placement proposal"]
#[derive(Debug)]
pub struct PlacementProposal<'a> {
    catalog: &'a ShapeCatalog,
    policy: PlacementPolicy,
    intent: PlacementIntent,
    world_owner: u64,
    actor_position: BlockPos,
    hit: SelectionHit,
    target: BlockPos,
    expected: BlockState,
}
#[must_use = "recover the placement proposal on rejected action"]
#[derive(Debug)]
pub struct PlacementFailure<'a> {
    pub proposal: PlacementProposal<'a>,
    pub error: PlacementError,
}

// Distinct trusted owners, policy, intent and work accounts remain explicit.
#[allow(clippy::too_many_arguments)]
pub fn propose_placement<'a>(
    actors: &Actors,
    bindings: &Bindings,
    interactions: &ResidentInteractions,
    catalog: &'a ShapeCatalog,
    policy: PlacementPolicy,
    intent: PlacementIntent,
    credits: &mut PlacementCredits,
    selection_credits: &mut SelectionCredits,
) -> Result<PlacementProposal<'a>, PlacementError> {
    if credits.actor_queries == 0 || credits.target_queries == 0 {
        return Err(PlacementError::WorkLimit);
    }
    credits.actor_queries -= 1;
    let actor_position = authority(actors, bindings, interactions, intent, policy.reach)?;
    let hit = select_resident(
        interactions.session(),
        catalog,
        actor_position,
        intent.delta,
        policy.selection,
        selection_credits,
    )
    .map_err(PlacementError::Selection)?
    .ok_or(PlacementError::NoHit)?;
    let target = adjacent(hit.position, hit.face.ok_or(PlacementError::OriginInside)?)?;
    if !within_reach(actor_position, target, policy.reach.maximum_distance_cells) {
        return Err(PlacementError::OutOfReach);
    }
    credits.target_queries -= 1;
    let expected = interactions
        .session()
        .block(target)
        .map_err(PlacementError::TargetUnavailable)?;
    if expected != policy.replaceable_state {
        return Err(PlacementError::NotReplaceable { actual: expected });
    }
    Ok(PlacementProposal {
        catalog,
        policy,
        intent,
        world_owner: interactions.session().checkpoint_owner(),
        actor_position,
        hit,
        target,
        expected,
    })
}

impl<'a> PlacementProposal<'a> {
    pub fn hit(&self) -> SelectionHit {
        self.hit
    }
    pub fn target(&self) -> BlockPos {
        self.target
    }
    pub fn expected(&self) -> BlockState {
        self.expected
    }
    pub fn replacement(&self) -> BlockState {
        self.policy.replacement_state
    }
    /// Accepted attempt consumes the proposal, including CAS conflict or edit failure.
    /// Rejection returns it inline; already spent readonly work is never refunded.
    #[allow(clippy::result_large_err)]
    pub fn apply(
        self,
        actors: &Actors,
        bindings: &Bindings,
        interactions: &mut ResidentInteractions,
        credits: &mut PlacementCredits,
        selection_credits: &mut SelectionCredits,
    ) -> Result<Vec<SessionCommandResult>, PlacementFailure<'a>> {
        match self.apply_inner(actors, bindings, interactions, credits, selection_credits) {
            Ok(results) => Ok(results),
            Err(error) => Err(PlacementFailure {
                proposal: self,
                error,
            }),
        }
    }
    fn apply_inner(
        &self,
        actors: &Actors,
        bindings: &Bindings,
        interactions: &mut ResidentInteractions,
        credits: &mut PlacementCredits,
        selection_credits: &mut SelectionCredits,
    ) -> Result<Vec<SessionCommandResult>, PlacementError> {
        let (_, command) =
            self.revalidate_for_commit(actors, bindings, interactions, credits, selection_credits)?;
        let results = interactions
            .advance(&[command])
            .map_err(PlacementError::Interaction)?;
        credits.actions -= 1;
        Ok(results)
    }
    /// Reuse the same readonly authority/geometry gate for a prepared joint action.
    /// This grants no action, spends no action credit and changes no owner.
    pub(crate) fn revalidate_for_commit(
        &self,
        actors: &Actors,
        bindings: &Bindings,
        interactions: &ResidentInteractions,
        credits: &mut PlacementCredits,
        selection_credits: &mut SelectionCredits,
    ) -> Result<(ActorHandle, BlockCommand), PlacementError> {
        if interactions.session().checkpoint_owner() != self.world_owner {
            return Err(PlacementError::WrongWorldOwner);
        }
        if credits.actor_queries == 0 || credits.actions == 0 {
            return Err(PlacementError::WorkLimit);
        }
        credits.actor_queries -= 1;
        let actor_position = authority(
            actors,
            bindings,
            interactions,
            self.intent,
            self.policy.reach,
        )?;
        if actor_position != self.actor_position {
            return Err(PlacementError::ActorMoved);
        }
        if !within_reach(
            actor_position,
            self.target,
            self.policy.reach.maximum_distance_cells,
        ) {
            return Err(PlacementError::OutOfReach);
        }
        let current = select_resident(
            interactions.session(),
            self.catalog,
            actor_position,
            self.intent.delta,
            self.policy.selection,
            selection_credits,
        )
        .map_err(PlacementError::Selection)?;
        if current != Some(self.hit) {
            return Err(PlacementError::SelectionChanged);
        }
        // Captured target expectation is never refreshed after intervening edits.
        let handle = bindings
            .resolve(self.intent.token, actors)
            .map_err(PlacementError::Binding)?;
        Ok((
            handle,
            BlockCommand {
                position: self.target,
                expected: self.expected,
                replacement: self.policy.replacement_state,
            },
        ))
    }
}

fn authority(
    actors: &Actors,
    bindings: &Bindings,
    interactions: &ResidentInteractions,
    intent: PlacementIntent,
    reach: BlockReachPolicy,
) -> Result<BlockPos, PlacementError> {
    let actor = bindings
        .resolve(intent.token, actors)
        .map_err(PlacementError::Binding)?;
    let view = actors.view(actor).map_err(PlacementError::Actor)?;
    if view.revision != intent.expected_actor_revision {
        return Err(PlacementError::Actor(ActorError::RevisionMismatch {
            expected: intent.expected_actor_revision,
            actual: view.revision,
        }));
    }
    interactions
        .session()
        .block(view.position)
        .map_err(PlacementError::ActorUnavailable)?;
    let distance = intent
        .delta
        .x
        .unsigned_abs()
        .max(intent.delta.y.unsigned_abs())
        .max(intent.delta.z.unsigned_abs());
    if u64::from(distance) > u64::from(reach.maximum_distance_cells) * u64::from(TICKS_PER_CELL) {
        return Err(PlacementError::OutOfReach);
    }
    Ok(view.position)
}
fn within_reach(actor: BlockPos, target: BlockPos, maximum: u32) -> bool {
    let x = (i64::from(target.x) - i64::from(actor.x)).abs();
    let y = (i64::from(target.y) - i64::from(actor.y)).abs();
    let z = (i64::from(target.z) - i64::from(actor.z)).abs();
    x.max(y).max(z) <= i64::from(maximum)
}
fn adjacent(position: BlockPos, face: Face) -> Result<BlockPos, PlacementError> {
    let mut target = position;
    match face {
        Face::NegativeX => target.x = target.x.checked_sub(1).ok_or(PlacementError::Boundary)?,
        Face::PositiveX => target.x = target.x.checked_add(1).ok_or(PlacementError::Boundary)?,
        Face::NegativeY => target.y = target.y.checked_sub(1).ok_or(PlacementError::Boundary)?,
        Face::PositiveY => target.y = target.y.checked_add(1).ok_or(PlacementError::Boundary)?,
        Face::NegativeZ => target.z = target.z.checked_sub(1).ok_or(PlacementError::Boundary)?,
        Face::PositiveZ => target.z = target.z.checked_add(1).ok_or(PlacementError::Boundary)?,
    }
    Ok(target)
}
