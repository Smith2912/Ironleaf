//! Isolated synthetic roots only; no live saves or real authentication.
#[path = "shared_alpha_v2.rs"]
mod data;
use ironleaf_storage::{
    RecordLimits,
    host::shared_alpha::{
        SharedBinding, SharedOpenInputs,
        shared_alpha_v2::{SharedV2Inputs, open_fresh_v2, open_resume_v2},
    },
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(1);
fn root() -> Result<PathBuf, String> {
    let p = std::env::temp_dir().join(format!(
        "ironleaf-v2-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&p).map_err(|e| format!("{e:?}"))?;
    Ok(p)
}
fn inputs(root: PathBuf) -> SharedV2Inputs {
    let value = data::fixture();
    SharedV2Inputs {
        shared: SharedOpenInputs {
            root,
            protected_roots: vec![],
            binding: SharedBinding {
                world_id: value.record.playable.world_id,
                identities: vec![[1; 16]],
                chunk: value.record.playable.world.position,
                profile: value.record.profile.clone(),
                source: value.record.ledger.source,
                protected_positions: vec![],
            },
            host_limits: RecordLimits {
                maximum_bytes: 65536,
                maximum_entries: 1024,
            },
            record_limits: data::limits(),
        },
        policy: value.policy,
    }
}
#[cfg(unix)]
#[test]
fn isolated_fresh_commit_resume_requires_exact_policy_and_epoch() -> Result<(), String> {
    let root = root()?;
    let value = data::fixture();
    let fresh = open_fresh_v2(inputs(root.clone())).map_err(|e| format!("{e:?}"))?;
    let mut bundle = fresh
        .initialize(value.clone())
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(bundle.record(), &value);
    assert_eq!(bundle.generation(), 1);
    bundle.observe_current().map_err(|e| format!("{e:?}"))?;
    let receipt = bundle
        .persist(value.clone(), 1)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(receipt.generation(), 2);
    assert_eq!(bundle.generation(), 2);
    bundle.observe_current().map_err(|e| format!("{e:?}"))?;
    drop(bundle);
    let marker = root.join(".ironleaf-writer.lock");
    assert!(marker.is_file());
    // Synthetic test-only reconciliation; production release remains separate.
    std::fs::remove_file(&marker).map_err(|e| format!("{e:?}"))?;
    let mut mismatch = inputs(root.clone());
    mismatch.policy.join_seed += 1;
    assert!(open_resume_v2(mismatch, 2).is_err());
    assert!(!marker.exists());
    assert!(open_resume_v2(inputs(root.clone()), 1).is_err());
    assert!(!marker.exists());
    let bundle = open_resume_v2(inputs(root.clone()), 2).map_err(|e| format!("{e:?}"))?;
    assert_eq!(bundle.record(), &value);
    assert_eq!(bundle.generation(), 2);
    drop(bundle);
    assert!(marker.is_file());
    std::fs::remove_file(marker).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(root.join("shared-alpha.ilxf")).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn two_residents_checkpoint_and_resume_preserves_distinct_records() -> Result<(), String> {
    use ironleaf_storage::{playable::IdentityEntry, shared_alpha_v2::ResidentTickV2};

    let root = root()?;
    let mut config = inputs(root.clone());
    config.shared.binding.identities.push([2; 16]);
    let mut initial = data::fixture();
    let mut second_actor = initial.record.playable.actors.entries[0].clone();
    second_actor.slot = 1;
    second_actor.position.x = 1;
    initial.record.playable.actors.entries.push(second_actor);
    initial.record.playable.identities.push(IdentityEntry {
        key: [2; 16],
        slot: 1,
        revision: 0,
    });
    let mut second_motion = initial.record.playable.motions[0];
    second_motion.slot = 1;
    second_motion.position_bits[0] = 1.5f64.to_bits();
    initial.record.playable.motions.push(second_motion);
    initial.resident_ticks.push(ResidentTickV2 {
        identity: [2; 16],
        actor_slot: 1,
        tick: 8,
    });
    let mut bundle = open_fresh_v2(config)
        .map_err(|e| format!("{e:?}"))?
        .initialize(initial.clone())
        .map_err(|e| format!("{e:?}"))?;
    let mut proposed = initial;
    proposed.record.ground.tick = 10;
    proposed.resident_ticks[0].tick = 10;
    proposed.resident_ticks[1].tick = 9;
    proposed.record.playable.motions[1].jump_delay = 3;
    let receipt = bundle
        .persist(proposed.clone(), 1)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(receipt.generation(), 2);
    assert_eq!(bundle.record(), &proposed);
    drop(bundle);

    // Test-only reconciliation in a newly allocated synthetic root.
    let marker = root.join(".ironleaf-writer.lock");
    std::fs::remove_file(&marker).map_err(|e| format!("{e:?}"))?;
    let mut resume_config = inputs(root.clone());
    resume_config.shared.binding.identities.push([2; 16]);
    let resumed = open_resume_v2(resume_config, 2).map_err(|e| format!("{e:?}"))?;
    assert_eq!(resumed.record(), &proposed);
    assert_eq!(resumed.generation(), 2);
    drop(resumed);
    std::fs::remove_file(marker).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(root.join("shared-alpha.ilxf")).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn crossed_resident_ticks_refuse_and_preserve_persisted_record() -> Result<(), String> {
    use ironleaf_storage::{
        host::shared_alpha::{SharedError, shared_alpha_v2::SharedV2Error},
        playable::IdentityEntry,
        shared_alpha_v2::{AlphaV2Error, ResidentTickV2},
    };

    let root = root()?;
    let mut config = inputs(root.clone());
    config.shared.binding.identities.push([2; 16]);
    let mut initial = data::fixture();
    let mut actor = initial.record.playable.actors.entries[0].clone();
    actor.slot = 1;
    actor.position.x = 1;
    initial.record.playable.actors.entries.push(actor);
    initial.record.playable.identities.push(IdentityEntry {
        key: [2; 16],
        slot: 1,
        revision: 0,
    });
    let mut motion = initial.record.playable.motions[0];
    motion.slot = 1;
    motion.position_bits[0] = 1.5f64.to_bits();
    initial.record.playable.motions.push(motion);
    initial.resident_ticks.push(ResidentTickV2 {
        identity: [2; 16],
        actor_slot: 1,
        tick: 8,
    });
    let mut bundle = open_fresh_v2(config)
        .map_err(|e| format!("{e:?}"))?
        .initialize(initial.clone())
        .map_err(|e| format!("{e:?}"))?;
    let target = root.join("shared-alpha.ilxf");
    let marker = root.join(".ironleaf-writer.lock");
    let before = std::fs::read(&target).map_err(|e| format!("{e:?}"))?;
    let mut crossed = initial.clone();
    crossed.resident_ticks[0].actor_slot = 1;
    crossed.resident_ticks[1].actor_slot = 0;
    let failure = bundle
        .persist(crossed.clone(), 1)
        .err()
        .ok_or("crossed resident slots accepted")?;
    assert!(matches!(
        failure.error,
        SharedV2Error::Codec(AlphaV2Error::Identity)
    ));
    assert_eq!(failure.proposed, crossed);
    assert_eq!(bundle.record(), &initial);
    assert_eq!(bundle.generation(), 1);
    assert!(matches!(
        bundle.observe_current(),
        Err(SharedV2Error::Shared(SharedError::Frozen))
    ));
    assert_eq!(
        std::fs::read(&target).map_err(|e| format!("{e:?}"))?,
        before
    );
    assert!(marker.is_file());
    drop(bundle);
    // Test-only reconciliation inside the newly allocated synthetic root.
    std::fs::remove_file(marker).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(target).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn changed_v2_world_policy_refuses_and_preserves_checkpoint() -> Result<(), String> {
    use ironleaf_storage::host::shared_alpha::{SharedError, shared_alpha_v2::SharedV2Error};

    let root = root()?;
    let original = data::fixture();
    let mut bundle = open_fresh_v2(inputs(root.clone()))
        .map_err(|e| format!("{e:?}"))?
        .initialize(original.clone())
        .map_err(|e| format!("{e:?}"))?;
    let target = root.join("shared-alpha.ilxf");
    let marker = root.join(".ironleaf-writer.lock");
    let before = std::fs::read(&target).map_err(|e| format!("{e:?}"))?;
    let mut changed = original.clone();
    changed.policy.join_seed += 1;
    let failure = bundle
        .persist(changed.clone(), 1)
        .err()
        .ok_or("changed world policy accepted")?;
    assert!(matches!(failure.error, SharedV2Error::PolicyMismatch));
    assert_eq!(failure.proposed, changed);
    assert_eq!(bundle.record(), &original);
    assert_eq!(bundle.generation(), 1);
    assert!(matches!(
        bundle.observe_current(),
        Err(SharedV2Error::Shared(SharedError::Frozen))
    ));
    assert_eq!(
        std::fs::read(&target).map_err(|e| format!("{e:?}"))?,
        before
    );
    assert!(marker.is_file());
    drop(bundle);
    // Test-only reconciliation inside the newly allocated synthetic root.
    std::fs::remove_file(marker).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(target).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn same_generation_changed_record_refuses_without_overwrite() -> Result<(), String> {
    use ironleaf_storage::{
        host::shared_alpha::{SharedError, shared_alpha_v2::SharedV2Error},
        shared_alpha_v2::encode_v2,
    };
    let root = root()?;
    let original = data::fixture();
    let mut bundle = open_fresh_v2(inputs(root.clone()))
        .map_err(|e| format!("{e:?}"))?
        .initialize(original.clone())
        .map_err(|e| format!("{e:?}"))?;
    let target = root.join("shared-alpha.ilxf");
    let marker = root.join(".ironleaf-writer.lock");
    let original_bytes = std::fs::read(&target).map_err(|e| format!("{e:?}"))?;
    let mut changed = original.clone();
    changed.record.ground.tick += 1;
    let mut replacement = original_bytes[..13].to_vec();
    replacement
        .extend_from_slice(&encode_v2(&changed, data::limits()).map_err(|e| format!("{e:?}"))?);
    std::fs::write(&target, &replacement).map_err(|e| format!("{e:?}"))?;

    let failure = bundle
        .persist(original.clone(), 1)
        .err()
        .ok_or("changed checkpoint accepted")?;
    assert!(matches!(
        failure.error,
        SharedV2Error::Shared(SharedError::TargetChanged)
    ));
    assert_eq!(failure.proposed, original);
    assert_eq!(bundle.record(), &original);
    assert_eq!(bundle.generation(), 1);
    assert!(matches!(
        bundle.observe_current(),
        Err(SharedV2Error::Shared(SharedError::Frozen))
    ));
    assert_eq!(
        std::fs::read(&target).map_err(|e| format!("{e:?}"))?,
        replacement
    );
    assert!(marker.is_file());
    drop(bundle);
    // Synthetic root only; do not model production reconciliation.
    std::fs::remove_file(marker).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(target).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn v1_record_refuses_v2_before_marker_creation() -> Result<(), String> {
    let root = root()?;
    let legacy =
        ironleaf_storage::host::shared_alpha::SharedStore::open_fresh(inputs(root.clone()).shared)
            .map_err(|e| format!("{e:?}"))?;
    let bundle = legacy
        .initialize(data::fixture().record)
        .map_err(|e| format!("{e:?}"))?;
    drop(bundle);
    let marker = root.join(".ironleaf-writer.lock");
    std::fs::remove_file(&marker).map_err(|e| format!("{e:?}"))?;
    assert!(open_resume_v2(inputs(root.clone()), 1).is_err());
    assert!(!marker.exists());
    std::fs::remove_file(root.join("shared-alpha.ilxf")).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn stale_persist_retains_original_bundle_and_exact_proposal() -> Result<(), String> {
    use ironleaf_storage::host::shared_alpha::{SharedError, shared_alpha_v2::SharedV2Error};
    let root = root()?;
    let initial = data::fixture();
    let mut bundle = open_fresh_v2(inputs(root.clone()))
        .map_err(|e| format!("{e:?}"))?
        .initialize(initial.clone())
        .map_err(|e| format!("{e:?}"))?;
    let target = root.join("shared-alpha.ilxf");
    let marker = root.join(".ironleaf-writer.lock");
    let bytes = std::fs::read(&target).map_err(|e| format!("{e:?}"))?;
    let mut proposed = initial.clone();
    proposed.record.ground.tick += 1;
    let failure = bundle
        .persist(proposed.clone(), 2)
        .err()
        .ok_or("stale epoch accepted")?;
    assert!(matches!(
        &failure.error,
        SharedV2Error::Shared(SharedError::GenerationMismatch)
    ));
    assert_eq!(failure.proposed, proposed);
    assert_eq!(bundle.record(), &initial);
    assert_eq!(bundle.generation(), 1);
    assert!(matches!(
        bundle.observe_current(),
        Err(SharedV2Error::Shared(SharedError::Frozen))
    ));
    assert_eq!(std::fs::read(&target).map_err(|e| format!("{e:?}"))?, bytes);
    assert!(marker.is_file());
    let again = bundle
        .persist(initial.clone(), 1)
        .err()
        .ok_or("frozen store accepted")?;
    assert!(matches!(
        &again.error,
        SharedV2Error::Shared(SharedError::Frozen)
    ));
    assert_eq!(again.proposed, initial);
    drop(bundle);
    assert!(marker.is_file());
    std::fs::remove_file(marker).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(target).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn replaced_target_refuses_without_touching_original_or_losing_proposal() -> Result<(), String> {
    use ironleaf_storage::host::shared_alpha::{SharedError, shared_alpha_v2::SharedV2Error};
    let root = root()?;
    let initial = data::fixture();
    let mut bundle = open_fresh_v2(inputs(root.clone()))
        .map_err(|e| format!("{e:?}"))?
        .initialize(initial.clone())
        .map_err(|e| format!("{e:?}"))?;
    let target = root.join("shared-alpha.ilxf");
    let backup_root = self::root()?;
    let backup = backup_root.join("synthetic-original");
    let marker = root.join(".ironleaf-writer.lock");
    let original = std::fs::read(&target).map_err(|e| format!("{e:?}"))?;
    std::fs::rename(&target, &backup).map_err(|e| format!("{e:?}"))?;
    std::fs::create_dir(&target).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        bundle.observe_current(),
        Err(SharedV2Error::Shared(SharedError::UnexpectedArtifact))
    ));
    assert_eq!(bundle.record(), &initial);
    let mut proposed = initial.clone();
    proposed.record.ground.tick += 1;
    let failure = bundle
        .persist(proposed.clone(), 1)
        .err()
        .ok_or("replaced target accepted")?;
    assert!(matches!(
        &failure.error,
        SharedV2Error::Shared(SharedError::UnexpectedArtifact)
    ));
    assert_eq!(failure.proposed, proposed);
    assert_eq!(bundle.record(), &initial);
    assert_eq!(bundle.generation(), 1);
    assert_eq!(
        std::fs::read(&backup).map_err(|e| format!("{e:?}"))?,
        original
    );
    assert!(target.is_dir());
    assert!(marker.is_file());
    drop(bundle);
    assert!(marker.is_file());
    std::fs::remove_dir(target).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(backup).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_file(marker).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(root).map_err(|e| format!("{e:?}"))?;
    std::fs::remove_dir(backup_root).map_err(|e| format!("{e:?}"))?;
    Ok(())
}
