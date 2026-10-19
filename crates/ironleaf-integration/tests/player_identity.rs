use ironleaf_integration::{
    actors::{ActorLimits, Actors},
    bindings::{BindingLimits, Bindings, HostPlayerKey},
    player_identity::{IdentityError, IdentityLimits, PlayerSnapshot},
};
use ironleaf_model::BlockPos;
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack},
    host::{CommitReport, Durability, StoredActors},
};

const OWNER: ActorLimits = ActorLimits {
    maximum_actors: 2,
    maximum_inventory_slots: 1,
    maximum_stack_count: 10,
};
const RECORD: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 100,
    maximum_actors: 2,
    maximum_slots_per_actor: 1,
    maximum_total_slots: 2,
};
const LIMITS: IdentityLimits = IdentityLimits {
    maximum_associations: 2,
    maximum_bytes: 68,
};
const KEY: HostPlayerKey = HostPlayerKey([7; 16]);
const RECEIPT: CommitReport = CommitReport {
    generation: 4,
    durability: Durability::FileAndDirectorySynced,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn owner() -> Result<Actors, String> {
    Actors::from_stored(
        &StoredActors {
            generation: 4,
            record: ActorRecord {
                entries: vec![StoredActor {
                    slot: 1,
                    revision: 9,
                    position: BlockPos { x: -3, y: 5, z: 8 },
                    maximum_stack_count: 10,
                    inventory: vec![Some(StoredStack {
                        item: 123,
                        count: 6,
                        wear: None,
                    })],
                }],
            },
        },
        OWNER,
        RECORD,
    )
    .map_err(show)
}

#[test]
fn reconnect_uses_fresh_handles_and_revocable_bindings_preserving_original_data()
-> Result<(), String> {
    let prior = owner()?;
    let old = prior.handle_at_slot(1).ok_or("old handle")?;
    let snapshot =
        PlayerSnapshot::capture(&prior, &[(KEY, old)], RECEIPT, LIMITS, RECORD).map_err(show)?;
    let restored = snapshot.restore(OWNER, LIMITS, RECORD).map_err(show)?;
    let fresh = restored.actors().handle_at_slot(1).ok_or("fresh handle")?;
    assert_ne!(old, fresh);
    assert!(restored.actors().view(old).is_err());
    let view = restored.actors().view(fresh).map_err(show)?;
    assert_eq!(view.revision, 9);
    assert_eq!(view.position, BlockPos { x: -3, y: 5, z: 8 });
    assert_eq!(view.inventory.slots()[0].ok_or("stack")?.count(), 6);
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let first = restored.reconnect(KEY, &mut bindings).map_err(show)?;
    assert_eq!(
        bindings.resolve(first, restored.actors()).map_err(show)?,
        fresh
    );
    bindings.revoke(first).map_err(show)?;
    let next = restored.reconnect(KEY, &mut bindings).map_err(show)?;
    assert_ne!(first, next);
    assert!(bindings.resolve(first, restored.actors()).is_err());
    assert_eq!(snapshot.generation(), 4);
    Ok(())
}

#[test]
fn uncertain_mismatched_dirty_and_incomplete_inputs_fail_without_grants() -> Result<(), String> {
    let mut actors = owner()?;
    let handle = actors.handle_at_slot(1).ok_or("handle")?;
    assert!(matches!(
        PlayerSnapshot::capture(
            &actors,
            &[(KEY, handle)],
            CommitReport {
                durability: Durability::DirectoryUnconfirmed,
                ..RECEIPT
            },
            LIMITS,
            RECORD
        ),
        Err(IdentityError::UncertainSave)
    ));
    assert!(matches!(
        PlayerSnapshot::capture(
            &actors,
            &[(KEY, handle)],
            CommitReport {
                generation: 3,
                ..RECEIPT
            },
            LIMITS,
            RECORD
        ),
        Err(IdentityError::GenerationMismatch)
    ));
    assert!(matches!(
        PlayerSnapshot::capture(&actors, &[], RECEIPT, LIMITS, RECORD),
        Err(IdentityError::IncompleteAssociations)
    ));
    actors.retire(handle).map_err(show)?;
    assert!(matches!(
        PlayerSnapshot::capture(&actors, &[], RECEIPT, LIMITS, RECORD),
        Err(IdentityError::DirtyActors)
    ));
    Ok(())
}

#[test]
fn exact_identity_budget_and_restore_failure_preserve_snapshot_custody() -> Result<(), String> {
    let actors = owner()?;
    let handle = actors.handle_at_slot(1).ok_or("handle")?;
    let exact = IdentityLimits {
        maximum_associations: 1,
        maximum_bytes: 40,
    };
    let snapshot =
        PlayerSnapshot::capture(&actors, &[(KEY, handle)], RECEIPT, exact, RECORD).map_err(show)?;
    assert!(matches!(
        snapshot.restore(
            OWNER,
            IdentityLimits {
                maximum_bytes: 39,
                ..exact
            },
            RECORD
        ),
        Err(IdentityError::ByteLimit)
    ));
    assert!(matches!(
        snapshot.restore(
            OWNER,
            IdentityLimits {
                maximum_associations: 0,
                ..exact
            },
            RECORD
        ),
        Err(IdentityError::Capacity)
    ));
    assert!(matches!(
        snapshot.restore(
            OWNER,
            IdentityLimits {
                maximum_associations: 257,
                ..exact
            },
            RECORD
        ),
        Err(IdentityError::InvalidLimits)
    ));
    assert!(
        snapshot
            .restore(
                ActorLimits {
                    maximum_actors: 1,
                    ..OWNER
                },
                exact,
                RECORD
            )
            .is_err()
    );
    assert_eq!(snapshot.generation(), 4);
    assert!(snapshot.restore(OWNER, exact, RECORD).is_ok());
    Ok(())
}

#[test]
fn mutation_blocks_reconnect_and_foreign_handle_is_rejected() -> Result<(), String> {
    let actors = owner()?;
    let handle = actors.handle_at_slot(1).ok_or("handle")?;
    let foreign = owner()?;
    assert!(matches!(
        PlayerSnapshot::capture(&foreign, &[(KEY, handle)], RECEIPT, LIMITS, RECORD),
        Err(IdentityError::Actor(_))
    ));
    let snapshot = PlayerSnapshot::capture(&actors, &[(KEY, handle)], RECEIPT, LIMITS, RECORD)
        .map_err(show)?;
    let mut restored = snapshot.restore(OWNER, LIMITS, RECORD).map_err(show)?;
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    assert_eq!(
        restored.reconnect(HostPlayerKey([8; 16]), &mut bindings),
        Err(IdentityError::UnknownIdentity)
    );
    let fresh = restored.actors().handle_at_slot(1).ok_or("fresh")?;
    restored.actors_mut().retire(fresh).map_err(show)?;
    assert_eq!(
        restored.reconnect(KEY, &mut bindings),
        Err(IdentityError::DirtyActors)
    );
    assert!(bindings.lookup(KEY).is_none());
    Ok(())
}

#[test]
fn duplicate_identity_or_actor_cannot_claim_another_resident_slot() -> Result<(), String> {
    let source = owner()?;
    let mut record = source
        .prepare_checkpoint(RECORD)
        .map_err(show)?
        .record()
        .clone();
    record.entries.insert(
        0,
        StoredActor {
            slot: 0,
            revision: 2,
            position: BlockPos { x: 0, y: 0, z: 0 },
            maximum_stack_count: 10,
            inventory: vec![None],
        },
    );
    let actors = Actors::from_stored(
        &StoredActors {
            generation: 4,
            record,
        },
        OWNER,
        RECORD,
    )
    .map_err(show)?;
    let first = actors.handle_at_slot(0).ok_or("first")?;
    let second = actors.handle_at_slot(1).ok_or("second")?;
    assert!(matches!(
        PlayerSnapshot::capture(
            &actors,
            &[(KEY, first), (KEY, second)],
            RECEIPT,
            LIMITS,
            RECORD
        ),
        Err(IdentityError::DuplicateIdentity)
    ));
    assert!(matches!(
        PlayerSnapshot::capture(
            &actors,
            &[(KEY, first), (HostPlayerKey([8; 16]), first)],
            RECEIPT,
            LIMITS,
            RECORD
        ),
        Err(IdentityError::DuplicateActor)
    ));
    // Canonical ordering is internal, independent of trusted caller input order.
    let snapshot = PlayerSnapshot::capture(
        &actors,
        &[(HostPlayerKey([8; 16]), second), (KEY, first)],
        RECEIPT,
        LIMITS,
        RECORD,
    )
    .map_err(show)?;
    let restored = snapshot.restore(OWNER, LIMITS, RECORD).map_err(show)?;
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 2,
    })
    .map_err(show)?;
    let token = restored.reconnect(KEY, &mut bindings).map_err(show)?;
    assert_eq!(
        bindings
            .resolve(token, restored.actors())
            .map_err(show)?
            .slot(),
        0
    );
    assert!(matches!(
        restored.reconnect(KEY, &mut bindings),
        Err(IdentityError::Binding(_))
    ));
    Ok(())
}

#[test]
fn empty_clean_snapshot_requires_header_and_known_durable_generation() -> Result<(), String> {
    let original = Actors::new(OWNER).map_err(show)?;
    // An unpersisted owner is dirty; missing generation cannot grant custody.
    assert!(matches!(
        PlayerSnapshot::capture(&original, &[], RECEIPT, LIMITS, RECORD),
        Err(IdentityError::DirtyActors)
    ));
    let clean = Actors::from_stored(
        &StoredActors {
            generation: 4,
            record: ActorRecord { entries: vec![] },
        },
        OWNER,
        RECORD,
    )
    .map_err(show)?;
    let exact = IdentityLimits {
        maximum_associations: 0,
        maximum_bytes: 12,
    };
    assert!(matches!(
        PlayerSnapshot::capture(
            &clean,
            &[],
            CommitReport {
                generation: 0,
                ..RECEIPT
            },
            exact,
            RECORD
        ),
        Err(IdentityError::GenerationMismatch)
    ));
    assert!(matches!(
        PlayerSnapshot::capture(
            &clean,
            &[],
            RECEIPT,
            IdentityLimits {
                maximum_bytes: 11,
                ..exact
            },
            RECORD
        ),
        Err(IdentityError::ByteLimit)
    ));
    let snapshot = PlayerSnapshot::capture(&clean, &[], RECEIPT, exact, RECORD).map_err(show)?;
    let restored = snapshot.restore(OWNER, exact, RECORD).map_err(show)?;
    assert!(restored.actors().is_empty());
    assert!(!restored.actors().is_dirty());
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 0,
    })
    .map_err(show)?;
    assert_eq!(
        restored.reconnect(KEY, &mut bindings),
        Err(IdentityError::UnknownIdentity)
    );
    Ok(())
}

#[test]
fn exhausted_saved_generation_conservatively_refuses_capture() -> Result<(), String> {
    let actors = Actors::from_stored(
        &StoredActors {
            generation: u64::MAX,
            record: ActorRecord { entries: vec![] },
        },
        OWNER,
        RECORD,
    )
    .map_err(show)?;
    assert!(matches!(
        PlayerSnapshot::capture(
            &actors,
            &[],
            CommitReport {
                generation: u64::MAX,
                ..RECEIPT
            },
            LIMITS,
            RECORD
        ),
        Err(IdentityError::Checkpoint(
            ironleaf_integration::actors::ActorCheckpointError::GenerationOverflow
        ))
    ));
    assert!(!actors.is_dirty());
    assert_eq!(actors.persisted_generation(), Some(u64::MAX));
    Ok(())
}
