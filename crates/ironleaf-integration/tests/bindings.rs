//! Independent binding fixture source. No tests or callbacks are executed here.
use ironleaf_integration::{
    actors::{ActorError, ActorLimits, ActorState, Actors},
    bindings::{BindingError, BindingLimits, Bindings, HostPlayerKey},
};
use ironleaf_model::BlockPos;
use ironleaf_sim::inventory::Inventory;
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor},
    host::StoredActors,
};

const PLAYER: HostPlayerKey = HostPlayerKey([1; 16]);
const OTHER: HostPlayerKey = HostPlayerKey([2; 16]);
const ACTORS: ActorLimits = ActorLimits {
    maximum_actors: 2,
    maximum_inventory_slots: 0,
    maximum_stack_count: 1,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn incoming() -> Result<ActorState, String> {
    Ok(ActorState {
        position: BlockPos {
            x: -1,
            y: 0,
            z: i32::MAX,
        },
        inventory: Inventory::new(0, 0, 1).map_err(show)?,
    })
}

#[test]
fn grant_uniqueness_capacity_and_zero_limits_preserve_existing_associations() -> Result<(), String>
{
    let mut actors = Actors::new(ACTORS).map_err(show)?;
    let first = actors.admit(incoming()?).map_err(show)?;
    let second = actors.admit(incoming()?).map_err(show)?;
    let mut zero = Bindings::new(BindingLimits {
        maximum_bindings: 0,
    })
    .map_err(show)?;
    assert_eq!(
        zero.grant(&actors, PLAYER, first),
        Err(BindingError::Capacity)
    );
    assert!(zero.lookup(PLAYER).is_none());
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let token = bindings.grant(&actors, PLAYER, first).map_err(show)?;
    assert_eq!(bindings.resolve(token, &actors), Ok(first));
    assert_eq!(bindings.lookup(PLAYER), Some(token));
    assert_eq!(
        bindings.grant(&actors, PLAYER, second),
        Err(BindingError::DuplicatePlayer)
    );
    assert_eq!(
        bindings.grant(&actors, OTHER, first),
        Err(BindingError::DuplicateActor)
    );
    assert_eq!(
        bindings.grant(&actors, OTHER, second),
        Err(BindingError::Capacity)
    );
    assert_eq!(bindings.resolve(token, &actors), Ok(first));
    assert_eq!(actors.view(first).map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn revoke_disconnect_and_reuse_invalidate_all_old_tokens() -> Result<(), String> {
    let mut actors = Actors::new(ACTORS).map_err(show)?;
    let actor = actors.admit(incoming()?).map_err(show)?;
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let old = bindings.grant(&actors, PLAYER, actor).map_err(show)?;
    bindings.revoke(old).map_err(show)?;
    assert_eq!(bindings.revoke(old), Err(BindingError::InvalidHandle));
    assert_eq!(
        bindings.resolve(old, &actors),
        Err(BindingError::InvalidHandle)
    );
    assert_eq!(
        bindings.disconnect(PLAYER),
        Err(BindingError::UnknownPlayer)
    );
    let fresh = bindings.grant(&actors, PLAYER, actor).map_err(show)?;
    assert_ne!(fresh, old);
    assert_eq!(
        bindings.resolve(old, &actors),
        Err(BindingError::InvalidHandle)
    );
    assert_eq!(bindings.resolve(fresh, &actors), Ok(actor));
    bindings.disconnect(PLAYER).map_err(show)?;
    assert!(bindings.lookup(PLAYER).is_none());
    assert_eq!(
        bindings.resolve(fresh, &actors),
        Err(BindingError::InvalidHandle)
    );
    assert_eq!(actors.view(actor).map_err(show)?.revision, 0);
    Ok(())
}

#[test]
fn foreign_tokens_and_retired_reused_actors_cannot_retarget_a_grant() -> Result<(), String> {
    let mut actors = Actors::new(ACTORS).map_err(show)?;
    let actor = actors.admit(incoming()?).map_err(show)?;
    let mut a = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let mut b = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let token = a.grant(&actors, PLAYER, actor).map_err(show)?;
    let foreign = b.grant(&actors, PLAYER, actor).map_err(show)?;
    assert_ne!(token, foreign);
    assert_eq!(
        a.resolve(foreign, &actors),
        Err(BindingError::InvalidHandle)
    );
    assert_eq!(a.revoke(foreign), Err(BindingError::InvalidHandle));
    let state = actors.retire(actor).map_err(show)?;
    let fresh_actor = actors.admit(state).map_err(show)?;
    assert_eq!(
        a.resolve(token, &actors),
        Err(BindingError::Actor(ActorError::InvalidHandle))
    );
    assert_eq!(
        a.grant(&actors, OTHER, actor),
        Err(BindingError::Actor(ActorError::InvalidHandle))
    );
    // Stale registry associations are explicit custody, not auto-repaired or retargeted.
    assert_eq!(a.lookup(PLAYER), Some(token));
    a.disconnect(PLAYER).map_err(show)?;
    let fresh = a.grant(&actors, PLAYER, fresh_actor).map_err(show)?;
    assert_eq!(a.resolve(fresh, &actors), Ok(fresh_actor));
    Ok(())
}

#[test]
fn borrowed_actor_restore_requires_new_host_grants_not_persisted_identity() -> Result<(), String> {
    let mut prior = Actors::new(ACTORS).map_err(show)?;
    let actor = prior.admit(incoming()?).map_err(show)?;
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let token = bindings.grant(&prior, PLAYER, actor).map_err(show)?;
    let source = StoredActors {
        generation: 1,
        record: ActorRecord {
            entries: vec![StoredActor {
                slot: actor.slot() as u32,
                revision: 4,
                position: BlockPos {
                    x: -1,
                    y: 0,
                    z: i32::MAX,
                },
                maximum_stack_count: 1,
                inventory: Vec::new(),
            }],
        },
    };
    let restored = Actors::from_stored(
        &source,
        ACTORS,
        ActorRecordLimits {
            maximum_bytes: 41,
            maximum_actors: 1,
            maximum_slots_per_actor: 0,
            maximum_total_slots: 0,
        },
    )
    .map_err(show)?;
    let fresh_actor = restored
        .handle_at_slot(actor.slot())
        .ok_or("missing restored actor")?;
    assert_ne!(fresh_actor, actor);
    assert_eq!(
        bindings.resolve(token, &restored),
        Err(BindingError::Actor(ActorError::InvalidHandle))
    );
    bindings.revoke(token).map_err(show)?;
    let fresh = bindings
        .grant(&restored, PLAYER, fresh_actor)
        .map_err(show)?;
    assert_eq!(bindings.resolve(fresh, &restored), Ok(fresh_actor));
    assert_eq!(restored.view(fresh_actor).map_err(show)?.revision, 4);
    assert_eq!(source.record.entries[0].revision, 4);
    Ok(())
}
