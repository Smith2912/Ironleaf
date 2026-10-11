//! Original connected world-and-actor translation validation.
use crate::{
    actor_sweep::{
        ActorSweepCredits, ActorSweepError, ActorSweepLimits, ActorSweepReport, inspect_actor_sweep,
    },
    actors::{ActorError, ActorHandle, ActorPositionError, ActorPositionReport, Actors},
    bindings::Bindings,
    block_selection::ShapeCatalog,
    body_motion::{
        BodyMotionError, BodyMotionIntent, BodyMotionPolicy, BodyMotionProposal, BodyMotionWork,
        propose_body_motion,
    },
    occupancy::BodyCatalog,
    session::WorldSession,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyCollisionMotionPolicy {
    pub motion: BodyMotionPolicy,
    pub actors: ActorSweepLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyCollisionMotionWork {
    pub motion: BodyMotionWork,
    pub actors: ActorSweepCredits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyCollisionMotionError {
    Motion(BodyMotionError),
    Actors(ActorSweepError),
}
#[must_use = "apply or explicitly discard the readonly collision proposal"]
#[derive(Debug)]
pub struct BodyCollisionMotionProposal<'a> {
    motion: BodyMotionProposal<'a>,
    bodies: &'a BodyCatalog,
    policy: BodyCollisionMotionPolicy,
    intent: BodyMotionIntent,
    handle: ActorHandle,
    inspection: ActorSweepReport,
}
#[must_use = "recover rejected collision proposal for explicit retry or discard"]
#[derive(Debug)]
pub struct BodyCollisionMotionFailure<'a> {
    pub proposal: BodyCollisionMotionProposal<'a>,
    pub error: BodyCollisionMotionError,
}
#[allow(clippy::too_many_arguments)]
pub fn propose_body_collision_motion<'a>(
    actors: &Actors,
    bindings: &Bindings,
    session: &WorldSession,
    catalog: &'a ShapeCatalog,
    bodies: &'a BodyCatalog,
    policy: BodyCollisionMotionPolicy,
    intent: BodyMotionIntent,
    work: &mut BodyCollisionMotionWork,
) -> Result<BodyCollisionMotionProposal<'a>, BodyCollisionMotionError> {
    let motion = propose_body_motion(
        actors,
        bindings,
        session,
        catalog,
        bodies,
        policy.motion,
        intent,
        &mut work.motion,
    )
    .map_err(BodyCollisionMotionError::Motion)?;
    let handle = motion.actor_handle();
    let inspection = inspect_actor_sweep(
        actors,
        bodies,
        handle,
        intent.delta,
        policy.motion.touch,
        policy.actors,
        &mut work.actors,
    )
    .map_err(BodyCollisionMotionError::Actors)?;
    Ok(BodyCollisionMotionProposal {
        motion,
        bodies,
        policy,
        intent,
        handle,
        inspection,
    })
}
impl<'a> BodyCollisionMotionProposal<'a> {
    pub fn inspection(&self) -> ActorSweepReport {
        self.inspection
    }
    #[allow(clippy::result_large_err)]
    pub fn apply(
        self,
        actors: &mut Actors,
        bindings: &Bindings,
        session: &WorldSession,
        work: &mut BodyCollisionMotionWork,
    ) -> Result<ActorPositionReport, BodyCollisionMotionFailure<'a>> {
        if let Err(error) = self.validate(actors, bindings, session, work) {
            return Err(BodyCollisionMotionFailure {
                proposal: self,
                error,
            });
        }
        let Self {
            motion,
            bodies,
            policy,
            intent,
            handle,
            inspection,
        } = self;
        match motion.apply(actors, bindings, session, &mut work.motion) {
            Ok(report) => Ok(report),
            Err(failure) => Err(BodyCollisionMotionFailure {
                proposal: Self {
                    motion: failure.proposal,
                    bodies,
                    policy,
                    intent,
                    handle,
                    inspection,
                },
                error: BodyCollisionMotionError::Motion(failure.error),
            }),
        }
    }
    fn validate(
        &self,
        actors: &Actors,
        bindings: &Bindings,
        session: &WorldSession,
        work: &mut BodyCollisionMotionWork,
    ) -> Result<(), BodyCollisionMotionError> {
        self.validate_authority(actors, bindings, session, &mut work.motion)
            .map_err(BodyCollisionMotionError::Motion)?;
        inspect_actor_sweep(
            actors,
            self.bodies,
            self.handle,
            self.intent.delta,
            self.policy.motion.touch,
            self.policy.actors,
            &mut work.actors,
        )
        .map_err(BodyCollisionMotionError::Actors)?;
        Ok(())
    }
    fn validate_authority(
        &self,
        actors: &Actors,
        bindings: &Bindings,
        session: &WorldSession,
        work: &mut BodyMotionWork,
    ) -> Result<(), BodyMotionError> {
        let world = self.motion.inspection();
        if session.checkpoint_owner() != world.world_owner {
            return Err(BodyMotionError::WrongWorldOwner);
        }
        let expected = self.motion.actor_change_revision();
        let actual = actors.change_revision();
        if expected != actual {
            return Err(BodyMotionError::ActorChanged { expected, actual });
        }
        let actual = session.step();
        if world.world_step != actual {
            return Err(BodyMotionError::WorldChanged {
                expected: world.world_step,
                actual,
            });
        }
        if work.actor_queries == 0 {
            return Err(BodyMotionError::WorkLimit);
        }
        work.actor_queries -= 1;
        let handle = bindings
            .resolve(self.intent.token, actors)
            .map_err(BodyMotionError::Binding)?;
        if handle != self.handle {
            return Err(BodyMotionError::Actor(ActorError::InvalidHandle));
        }
        let actor = actors.view(handle).map_err(BodyMotionError::Actor)?;
        if actor.revision != self.intent.expected_actor_revision {
            return Err(BodyMotionError::Actor(ActorError::RevisionMismatch {
                expected: self.intent.expected_actor_revision,
                actual: actor.revision,
            }));
        }
        if actor.position != world.start {
            return Err(BodyMotionError::Position(
                ActorPositionError::PositionMismatch {
                    expected: world.start,
                    actual: actor.position,
                },
            ));
        }
        Ok(())
    }
}
pub static RETAINED_SIZES: [usize; 2] = [
    core::mem::size_of::<BodyCollisionMotionProposal<'static>>(),
    core::mem::size_of::<BodyCollisionMotionFailure<'static>>(),
];
const _: () = assert!(core::mem::size_of::<BodyCollisionMotionProposal<'static>>() <= 1024);
const _: () = assert!(core::mem::size_of::<BodyCollisionMotionFailure<'static>>() <= 1024);
