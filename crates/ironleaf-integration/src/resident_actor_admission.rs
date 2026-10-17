//! Trusted host admission into resident world and actor body custody.
//! This creates no authenticated session, binding, Minecraft entity or wire ID.
use crate::{
    actor_sweep::{ActorSweepCredits, ActorSweepLimits},
    actors::{ActorAdmission, ActorError, ActorHandle, Actors},
    block_selection::ShapeCatalog,
    body_admission::{IncomingBodyError, IncomingBodyReport, inspect_incoming_body},
    body_sweep::{SweepCredits, SweepError, SweepLimits, SweepReport, inspect_body_sweep},
    occupancy::{BodyBox, BodyCatalog, BodyCatalogError, TouchPolicy},
    session::WorldSession,
};
use ironleaf_sim::movement::MotionDelta;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidentActorAdmissionPolicy {
    pub touch: TouchPolicy,
    pub world: SweepLimits,
    pub actors: ActorSweepLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidentActorAdmissionWork {
    pub world: SweepCredits,
    pub actors: ActorSweepCredits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidentActorAdmissionErrorKind {
    World(SweepError),
    Bodies(IncomingBodyError),
    Actor(ActorError),
    Catalog(BodyCatalogError),
}
#[must_use = "recover incoming actor and inventory after refusal"]
#[derive(Debug)]
pub struct ResidentActorAdmissionError {
    pub actor: ActorAdmission,
    pub error: ResidentActorAdmissionErrorKind,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidentActorAdmissionReport {
    pub handle: ActorHandle,
    pub world: SweepReport,
    pub actors: IncomingBodyReport,
}

/// Full readonly world evidence precedes all-existing-actor evidence. Work already
/// charged on a refused inspection is retained; it is never implicitly refunded.
/// The exclusive actor/catalog borrows and immutable world/shape borrows span
/// inspection, preparation, fallible catalog staging and direct commit.
#[allow(clippy::too_many_arguments, clippy::result_large_err)]
pub fn admit_resident_actor(
    actors: &mut Actors,
    bodies: &mut BodyCatalog,
    session: &WorldSession,
    shapes: &ShapeCatalog,
    actor: ActorAdmission,
    body: &[BodyBox],
    policy: ResidentActorAdmissionPolicy,
    work: &mut ResidentActorAdmissionWork,
) -> Result<ResidentActorAdmissionReport, ResidentActorAdmissionError> {
    let world = match inspect_body_sweep(
        session,
        shapes,
        body,
        actor.position,
        MotionDelta { x: 0, y: 0, z: 0 },
        policy.touch,
        policy.world,
        &mut work.world,
    ) {
        Ok(report) => report,
        Err(error) => {
            return Err(ResidentActorAdmissionError {
                actor,
                error: ResidentActorAdmissionErrorKind::World(error),
            });
        }
    };
    let existing = match inspect_incoming_body(
        actors,
        bodies,
        body,
        actor.position,
        policy.touch,
        policy.actors,
        &mut work.actors,
    ) {
        Ok(report) => report,
        Err(error) => {
            return Err(ResidentActorAdmissionError {
                actor,
                error: ResidentActorAdmissionErrorKind::Bodies(error),
            });
        }
    };
    let prepared =
        actors
            .prepare_admission(actor)
            .map_err(|failure| ResidentActorAdmissionError {
                actor: failure.actor,
                error: ResidentActorAdmissionErrorKind::Actor(failure.error),
            })?;
    let staged = match bodies.with_added_body(prepared.handle(), body) {
        Ok(catalog) => catalog,
        Err(error) => {
            return Err(ResidentActorAdmissionError {
                actor: prepared.cancel(),
                error: ResidentActorAdmissionErrorKind::Catalog(error),
            });
        }
    };
    // Every recoverable check/allocation is complete. No callback or query can
    // observe an actor lacking its staged mapping between these direct writes.
    let handle = prepared.commit();
    *bodies = staged;
    Ok(ResidentActorAdmissionReport {
        handle,
        world,
        actors: existing,
    })
}
