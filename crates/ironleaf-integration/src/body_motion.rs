//! Original whole-segment host-body motion; no inferred vanilla physics.
use crate::{
    actors::{ActorError, ActorHandle, ActorPositionError, ActorPositionReport, Actors},
    bindings::{BindingError, BindingToken, Bindings},
    block_selection::ShapeCatalog,
    body_sweep::{SweepCredits, SweepError, SweepLimits, SweepReport, inspect_body_sweep},
    occupancy::{BodyCatalog, TouchPolicy},
    session::WorldSession,
};
use ironleaf_model::BlockPos;
use ironleaf_sim::movement::MotionDelta;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyMotionIntent {
    pub token: BindingToken,
    pub expected_actor_revision: u64,
    pub delta: MotionDelta,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyMotionPolicy {
    pub touch: TouchPolicy,
    pub limits: SweepLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyMotionWork {
    pub actor_queries: usize,
    pub sweep: SweepCredits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyMotionError {
    WorkLimit,
    Binding(BindingError),
    Actor(ActorError),
    Position(ActorPositionError),
    Sweep(SweepError),
    UnmappedBody(ActorHandle),
    ActorChanged { expected: u64, actual: u64 },
    WorldChanged { expected: u64, actual: u64 },
    WrongWorldOwner,
}
#[must_use = "apply explicitly or discard the readonly swept-body proposal"]
#[derive(Debug)]
pub struct BodyMotionProposal<'a> {
    catalog: &'a ShapeCatalog,
    bodies: &'a BodyCatalog,
    policy: BodyMotionPolicy,
    intent: BodyMotionIntent,
    handle: ActorHandle,
    actor_position: BlockPos,
    actor_revision: u64,
    sweep: SweepReport,
}
#[must_use = "recover the rejected motion proposal for explicit retry or discard"]
#[derive(Debug)]
pub struct BodyMotionFailure<'a> {
    pub proposal: BodyMotionProposal<'a>,
    pub error: BodyMotionError,
}

// Trusted owners, geometry, policy, untrusted request and work remain separate.
#[allow(clippy::too_many_arguments)]
pub fn propose_body_motion<'a>(
    actors: &Actors,
    bindings: &Bindings,
    session: &WorldSession,
    catalog: &'a ShapeCatalog,
    bodies: &'a BodyCatalog,
    policy: BodyMotionPolicy,
    intent: BodyMotionIntent,
    work: &mut BodyMotionWork,
) -> Result<BodyMotionProposal<'a>, BodyMotionError> {
    let (handle, position) = authority(actors, bindings, intent, work)?;
    let body = bodies
        .boxes(handle)
        .ok_or(BodyMotionError::UnmappedBody(handle))?;
    let sweep = inspect_body_sweep(
        session,
        catalog,
        body,
        position,
        intent.delta,
        policy.touch,
        policy.limits,
        &mut work.sweep,
    )
    .map_err(BodyMotionError::Sweep)?;
    Ok(BodyMotionProposal {
        catalog,
        bodies,
        policy,
        intent,
        handle,
        actor_position: position,
        actor_revision: actors.change_revision(),
        sweep,
    })
}

fn authority(
    actors: &Actors,
    bindings: &Bindings,
    intent: BodyMotionIntent,
    work: &mut BodyMotionWork,
) -> Result<(ActorHandle, BlockPos), BodyMotionError> {
    if work.actor_queries == 0 {
        return Err(BodyMotionError::WorkLimit);
    }
    work.actor_queries -= 1;
    let handle = bindings
        .resolve(intent.token, actors)
        .map_err(BodyMotionError::Binding)?;
    let actor = actors.view(handle).map_err(BodyMotionError::Actor)?;
    if actor.revision != intent.expected_actor_revision {
        return Err(BodyMotionError::Actor(ActorError::RevisionMismatch {
            expected: intent.expected_actor_revision,
            actual: actor.revision,
        }));
    }
    Ok((handle, actor.position))
}

impl<'a> BodyMotionProposal<'a> {
    pub(crate) fn actor_handle(&self) -> ActorHandle {
        self.handle
    }
    pub fn inspection(&self) -> SweepReport {
        self.sweep
    }
    pub fn actor_change_revision(&self) -> u64 {
        self.actor_revision
    }

    // Bounded inline custody avoids fallible allocation when returning rejection.
    #[allow(clippy::result_large_err)]
    pub fn apply(
        self,
        actors: &mut Actors,
        bindings: &Bindings,
        session: &WorldSession,
        work: &mut BodyMotionWork,
    ) -> Result<ActorPositionReport, BodyMotionFailure<'a>> {
        match self.apply_inner(actors, bindings, session, work) {
            Ok(report) => Ok(report),
            Err(error) => Err(BodyMotionFailure {
                proposal: self,
                error,
            }),
        }
    }
    fn apply_inner(
        &self,
        actors: &mut Actors,
        bindings: &Bindings,
        session: &WorldSession,
        work: &mut BodyMotionWork,
    ) -> Result<ActorPositionReport, BodyMotionError> {
        if session.checkpoint_owner() != self.sweep.world_owner {
            return Err(BodyMotionError::WrongWorldOwner);
        }
        let actual = actors.change_revision();
        if actual != self.actor_revision {
            return Err(BodyMotionError::ActorChanged {
                expected: self.actor_revision,
                actual,
            });
        }
        let actual = session.step();
        if actual != self.sweep.world_step {
            return Err(BodyMotionError::WorldChanged {
                expected: self.sweep.world_step,
                actual,
            });
        }
        let (handle, position) = authority(actors, bindings, self.intent, work)?;
        if handle != self.handle {
            return Err(BodyMotionError::Actor(ActorError::InvalidHandle));
        }
        if position != self.actor_position {
            return Err(BodyMotionError::Position(
                ActorPositionError::PositionMismatch {
                    expected: self.actor_position,
                    actual: position,
                },
            ));
        }
        let body = self
            .bodies
            .boxes(handle)
            .ok_or(BodyMotionError::UnmappedBody(handle))?;
        let sweep = inspect_body_sweep(
            session,
            self.catalog,
            body,
            position,
            self.intent.delta,
            self.policy.touch,
            self.policy.limits,
            &mut work.sweep,
        )
        .map_err(BodyMotionError::Sweep)?;
        let prepared = actors
            .prepare_position(
                handle,
                self.intent.expected_actor_revision,
                position,
                sweep.end,
            )
            .map_err(BodyMotionError::Position)?;
        // All authority, whole-path geometry and checked counters validated first.
        // No query, allocation, callback or returned error follows live installation.
        Ok(prepared.commit())
    }
}

pub const RETAINED_SIZE_NAMES: [&str; 3] = [
    "BodyMotionProposal",
    "BodyMotionFailure",
    "ActorPositionReport",
];
pub static RETAINED_SIZES: [usize; 3] = [
    core::mem::size_of::<BodyMotionProposal<'static>>(),
    core::mem::size_of::<BodyMotionFailure<'static>>(),
    core::mem::size_of::<ActorPositionReport>(),
];
const _: () = assert!(core::mem::size_of::<BodyMotionProposal<'static>>() <= 512);
const _: () = assert!(core::mem::size_of::<BodyMotionFailure<'static>>() <= 768);
const _: () = assert!(core::mem::size_of::<ActorPositionReport>() <= 128);
