//! Synthetic two-actor transaction checks; no geometry or admission proof.
use super::*;

fn fixture() -> Result<(Actors, ActorHandle, ActorHandle), String> {
    let mut owner = Actors::new(ActorLimits {
        maximum_actors: 2,
        maximum_inventory_slots: 2,
        maximum_stack_count: 8,
    })
    .map_err(|e| format!("{e:?}"))?;
    let admit = |owner: &mut Actors, x| {
        owner
            .admit(ActorState {
                position: BlockPos { x, y: 1, z: 0 },
                inventory: Inventory::new(2, 2, 8).map_err(|e| format!("{e:?}"))?,
            })
            .map_err(|e| format!("{:?}", e.error))
    };
    let first = admit(&mut owner, 0)?;
    let second = admit(&mut owner, 1)?;
    owner.dirty = false;
    Ok((owner, first, second))
}
fn request(handle: ActorHandle, origin: i32, target: i32) -> ActorPositionRequest {
    ActorPositionRequest {
        handle,
        expected_revision: 0,
        expected_position: BlockPos {
            x: origin,
            y: 1,
            z: 0,
        },
        target: BlockPos {
            x: target,
            y: 1,
            z: 0,
        },
    }
}
#[test]
fn dropped_batch_leaves_both_actors_and_owner_unchanged() -> Result<(), String> {
    let (mut owner, first, second) = fixture()?;
    let before = owner.change_revision;
    {
        let guard = owner
            .prepare_positions(&[request(first, 0, 2), request(second, 1, 3)])
            .map_err(|e| format!("{e:?}"))?;
        let (a, b) = guard.reports();
        assert_eq!(a.change_revision, before + 1);
        assert_eq!(b.ok_or("second report")?.change_revision, before + 2);
    }
    assert_eq!(
        owner.view(first).map_err(|e| format!("{e:?}"))?.position.x,
        0
    );
    assert_eq!(
        owner.view(second).map_err(|e| format!("{e:?}"))?.position.x,
        1
    );
    assert_eq!(owner.view(first).map_err(|e| format!("{e:?}"))?.revision, 0);
    assert_eq!(
        owner.view(second).map_err(|e| format!("{e:?}"))?.revision,
        0
    );
    assert_eq!(owner.change_revision, before);
    assert!(!owner.dirty);
    Ok(())
}
#[test]
fn reversed_batch_commits_both_in_request_order() -> Result<(), String> {
    let (mut owner, first, second) = fixture()?;
    let before = owner.change_revision;
    let (a, b) = owner
        .prepare_positions(&[request(second, 1, 4), request(first, 0, 5)])
        .map_err(|e| format!("{e:?}"))?
        .commit();
    assert_eq!(a.handle, second);
    assert_eq!(b.ok_or("second report")?.handle, first);
    assert_eq!(
        owner.view(first).map_err(|e| format!("{e:?}"))?.position.x,
        5
    );
    assert_eq!(
        owner.view(second).map_err(|e| format!("{e:?}"))?.position.x,
        4
    );
    assert_eq!(owner.view(first).map_err(|e| format!("{e:?}"))?.revision, 1);
    assert_eq!(
        owner.view(second).map_err(|e| format!("{e:?}"))?.revision,
        1
    );
    assert_eq!(owner.change_revision, before + 2);
    assert!(owner.dirty);
    Ok(())
}
#[test]
fn duplicate_stale_and_global_overflow_refuse_without_publication() -> Result<(), String> {
    let (mut owner, first, second) = fixture()?;
    let before = owner.change_revision;
    assert!(matches!(
        owner.prepare_positions(&[]),
        Err(ActorBatchPositionError::Empty)
    ));
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2); 3]),
        Err(ActorBatchPositionError::TooMany)
    ));
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2), request(first, 0, 3)]),
        Err(ActorBatchPositionError::Duplicate)
    ));
    let mut stale = request(second, 1, 3);
    stale.expected_revision = 1;
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2), stale]),
        Err(ActorBatchPositionError::Position(
            ActorPositionError::Actor(ActorError::RevisionMismatch { .. })
        ))
    ));
    assert_eq!(owner.change_revision, before);
    assert!(!owner.dirty);
    owner.change_revision = u64::MAX - 1;
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2), request(second, 1, 3)]),
        Err(ActorBatchPositionError::Position(
            ActorPositionError::Actor(ActorError::ChangeRevisionOverflow)
        ))
    ));
    assert_eq!(owner.change_revision, u64::MAX - 1);
    assert_eq!(
        owner.view(first).map_err(|e| format!("{e:?}"))?.position.x,
        0
    );
    assert_eq!(
        owner.view(second).map_err(|e| format!("{e:?}"))?.position.x,
        1
    );
    assert!(!owner.dirty);
    Ok(())
}

#[test]
fn reused_slot_rejects_stale_generation_and_preserves_inventories() -> Result<(), String> {
    let (mut owner, first, old) = fixture()?;
    let _retired = owner.retire(old).map_err(|e| format!("{e:?}"))?;
    let replacement = owner
        .admit(ActorState {
            position: BlockPos { x: 1, y: 1, z: 0 },
            inventory: Inventory::new(2, 2, 8).map_err(|e| format!("{e:?}"))?,
        })
        .map_err(|e| format!("{:?}", e.error))?;
    assert_eq!(old.slot(), replacement.slot());
    assert_ne!(old.generation(), replacement.generation());
    owner.dirty = false;
    let revision = owner.change_revision;
    let a = owner
        .view(first)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .clone();
    let b = owner
        .view(replacement)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .clone();
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2), request(old, 1, 3)]),
        Err(ActorBatchPositionError::Position(
            ActorPositionError::Actor(ActorError::InvalidHandle)
        ))
    ));
    assert_eq!(
        owner.view(first).map_err(|e| format!("{e:?}"))?.inventory,
        &a
    );
    assert_eq!(
        owner
            .view(replacement)
            .map_err(|e| format!("{e:?}"))?
            .inventory,
        &b
    );
    assert_eq!(owner.change_revision, revision);
    assert!(!owner.dirty);
    Ok(())
}

#[test]
fn one_actor_and_invalid_owner_position_and_actor_overflow_are_checked() -> Result<(), String> {
    let (mut owner, first, second) = fixture()?;
    let (_other, foreign, _) = fixture()?;
    let start = owner.change_revision;
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2), request(foreign, 0, 4)]),
        Err(ActorBatchPositionError::Position(
            ActorPositionError::Actor(ActorError::InvalidHandle)
        ))
    ));
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2), request(second, 9, 4)]),
        Err(ActorBatchPositionError::Position(
            ActorPositionError::PositionMismatch { .. }
        ))
    ));
    let second_index = owner.index(second).map_err(|e| format!("{e:?}"))?;
    let actor = owner.slots[second_index].actor.as_mut().ok_or("actor")?;
    actor.revision = u64::MAX;
    let mut overflow = request(second, 1, 4);
    overflow.expected_revision = u64::MAX;
    assert!(matches!(
        owner.prepare_positions(&[request(first, 0, 2), overflow]),
        Err(ActorBatchPositionError::Position(
            ActorPositionError::Actor(ActorError::RevisionOverflow)
        ))
    ));
    assert_eq!(owner.change_revision, start);
    assert_eq!(
        owner.view(first).map_err(|e| format!("{e:?}"))?.position.x,
        0
    );
    assert!(!owner.dirty);
    let (report, no_second) = owner
        .prepare_positions(&[request(first, 0, 2)])
        .map_err(|e| format!("{e:?}"))?
        .commit();
    assert!(no_second.is_none());
    assert_eq!(report.change_revision, start + 1);
    assert_eq!(
        owner.view(first).map_err(|e| format!("{e:?}"))?.position.x,
        2
    );
    Ok(())
}
