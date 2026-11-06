use ironleaf_storage::{
    host::shared_alpha::shared_alpha_v2::{SharedV2Inputs, open_fresh_v2, open_resume_v2},
    shared_alpha_v2::{
        AlphaBiomeV2, AlphaDimensionV2, AlphaWorldPolicyV2, OriginalGenerationV2, ResidentTickV2,
        SharedAlphaRecordV2,
    },
};

fn bridge_v2_fixture() -> SharedAlphaRecordV2 {
    let record = fixture();
    let resident_ticks = record
        .playable
        .identities
        .iter()
        .map(|entry| ResidentTickV2 {
            identity: entry.key,
            actor_slot: entry.slot,
            tick: record.ground.tick,
        })
        .collect();
    SharedAlphaRecordV2 {
        policy: AlphaWorldPolicyV2 {
            world_id: record.playable.world_id,
            policy_id: [6; 16],
            protocol_version: 777,
            dimension: AlphaDimensionV2::Overworld,
            biome: AlphaBiomeV2::Plains,
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            height: 384,
            sea_level: 63,
            join_seed: 7,
            generation_kind: OriginalGenerationV2::FixedYardV1,
            generation_seed: None,
            generation_settings: [8; 32],
            motion_profile_bits: [0.42f64, 0.08, 0.98, 1.2].map(f64::to_bits),
            scheduler_version: 1,
        },
        resident_ticks,
        record,
    }
}

fn bridge_v2_bundle(root: &Path, saved: SharedAlphaRecordV2) -> Result<ResumeBundleV2, String> {
    let inputs = SharedV2Inputs {
        shared: input(root.to_path_buf()),
        policy: saved.policy.clone(),
    };
    let fresh = open_fresh_v2(inputs).map_err(|e| format!("{e:?}"))?;
    fresh.initialize(saved).map_err(|e| format!("{e:?}"))
}

#[test]
fn v1_owner_does_not_invent_v2_provenance() -> Result<(), String> {
    let root = temp_root()?;
    let bundle = checkpoint_fixture(&root)?;
    let mut owner = SharedAlphaOwner::resume(bundle).map_err(|_| "resume failed".to_owned())?;
    assert!(owner.retained_v2_record().is_none());
    let checkpoint = owner.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
    drop(checkpoint);
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn v2_resume_retains_exact_record_and_refuses_mutation_and_checkpoint() -> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let mut owner =
        SharedAlphaOwner::resume_v2(bundle).map_err(|_| "v2 resume failed".to_owned())?;
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    assert_eq!(owner.generation(), 1);
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    assert!(matches!(
        owner.prepare_inventory_click(HostPlayerKey([1; 16]), 7, 0, 0, ClickButton::Left),
        Err(SharedInventoryError::Frozen)
    ));
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    assert!(root.join(".ironleaf-writer.lock").is_file());
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn v2_reconstruction_preflight_refusal_keeps_original_bundle() -> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    // The public entry calls this same helper with MAX_PLAYERS; a narrower
    // test-only limit exercises the real typed failure-custody branch.
    let failure = match SharedAlphaOwner::resume_v2_with_limit(bundle, 1) {
        Ok(_) => return Err("two-player bundle unexpectedly admitted".to_owned()),
        Err(failure) => failure,
    };
    assert!(matches!(failure.error, SharedResumeError::Shape));
    assert_eq!(failure.bundle.record(), &saved);
    assert_eq!(failure.bundle.generation(), 1);
    assert!(root.join(".ironleaf-writer.lock").is_file());
    drop(failure);
    remove_fixture(&root)
}

#[cfg(unix)]
#[test]
fn v2_reopened_store_remains_bound_to_the_resumed_owner() -> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let mut bundle = bridge_v2_bundle(&root, saved.clone())?;
    let receipt = bundle
        .persist(saved.clone(), 1)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(receipt.generation(), 2);
    drop(bundle);

    // Test-only reconciliation of the marker in this synthetic root.
    let marker = root.join(".ironleaf-writer.lock");
    assert!(marker.is_file());
    std::fs::remove_file(&marker).map_err(|e| format!("{e:?}"))?;
    let inputs = || SharedV2Inputs {
        shared: input(root.clone()),
        policy: saved.policy.clone(),
    };
    let mut mismatch = inputs();
    mismatch.policy.join_seed += 1;
    assert!(open_resume_v2(mismatch, 2).is_err());
    assert!(open_resume_v2(inputs(), 1).is_err());
    assert!(!marker.exists());
    let bundle = open_resume_v2(inputs(), 2).map_err(|e| format!("{e:?}"))?;
    let mut owner =
        SharedAlphaOwner::resume_v2(bundle).map_err(|_| "v2 resume failed".to_owned())?;
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    assert_eq!(owner.generation(), 2);
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    assert!(marker.is_file());
    drop(owner);
    remove_fixture(&root)
}
