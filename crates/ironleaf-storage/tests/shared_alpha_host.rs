//! Original inactive shared-alpha record fixtures; no host IO or native facts.
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{
    RecordLimits,
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear},
    host::shared_alpha::{SharedBinding, SharedOpenInputs, SharedStore},
    playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    shared_alpha_record::*,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};

fn limits() -> SurvivalLimits {
    SurvivalLimits {
        maximum_bytes: 65536,
        maximum_ground_items: 16,
        maximum_tool_durability: 100,
        playable: PlayableLimits {
            maximum_bytes: 64000,
            maximum_identities: 2,
            world: SnapshotLimits {
                maximum_bytes: 16000,
                maximum_entries: 1024,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 4096,
                maximum_actors: 2,
                maximum_slots_per_actor: 42,
                maximum_total_slots: 84,
            },
        },
    }
}
fn stack(item: u32, count: u32) -> StoredStack {
    StoredStack {
        item,
        count,
        wear: None,
    }
}
fn tool(item: u32, damage: u32, maximum: u32) -> StoredStack {
    StoredStack {
        item,
        count: 1,
        wear: Some(StoredToolWear { damage, maximum }),
    }
}
fn fixture() -> SharedAlphaRecord {
    let mut a = vec![None; 42];
    a[41] = Some(stack(103, 2));
    a[0] = Some(tool(106, 1, 11));
    let mut b = vec![None; 42];
    b[0] = Some(tool(107, 2, 19));
    let actor = |slot, inventory| StoredActor {
        slot,
        revision: 7,
        position: BlockPos { x: 0, y: 1, z: 0 },
        maximum_stack_count: 64,
        inventory,
    };
    let motion = |slot| MotionEntry {
        slot,
        revision: 7,
        position_bits: [0.5f64.to_bits(), 1f64.to_bits(), 0.5f64.to_bits()],
        vertical_velocity_bits: 0f64.to_bits(),
        jump_delay: 0,
        flags: 1,
    };
    let mut table = [None; 9];
    table[0] = Some(stack(102, 2));
    SharedAlphaRecord {
        playable: PlayableRecord {
            world_id: [5; 16],
            world: ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![
                    (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(11)),
                    (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(12)),
                ],
            },
            actors: ActorRecord {
                entries: vec![actor(0, a), actor(1, b)],
            },
            identities: vec![
                IdentityEntry {
                    key: [1; 16],
                    slot: 0,
                    revision: 7,
                },
                IdentityEntry {
                    key: [2; 16],
                    slot: 1,
                    revision: 7,
                },
            ],
            motions: vec![motion(0), motion(1)],
            resources: None,
        },
        profile: SurvivalProfile {
            binding: [1; 16],
            items: [101, 102, 103, 104, 105, 106, 107],
            states: [0, 11, 12, 13, 14, 15].map(BlockState),
            tool_durability: [11, 19],
            stack_limit: 64,
            protected: vec![],
        },
        ledger: SurvivalLedger {
            revision: 4,
            source: MaterialUnits { wood: 24, stone: 4 },
            destroyed: MaterialUnits::default(),
            tools: [
                ToolBudget {
                    issued: 1,
                    broken: 0,
                    issued_wear: 11,
                    spent_wear: 1,
                },
                ToolBudget {
                    issued: 1,
                    broken: 0,
                    issued_wear: 19,
                    spent_wear: 2,
                },
            ],
        },
        table,
        table_owner: Some([1; 16]),
        ground: StoredGroundState {
            revision: 2,
            tick: 9,
            next_id: 1,
            entries: vec![],
        },
    }
}

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(1);
fn fresh_dir() -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join(format!(
        "ironleaf-shared-host-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    Ok(path)
}
fn inputs(root: PathBuf) -> SharedOpenInputs {
    let record = fixture();
    SharedOpenInputs {
        root,
        protected_roots: vec![],
        host_limits: RecordLimits {
            maximum_bytes: 16000,
            maximum_entries: 1024,
        },
        record_limits: limits(),
        binding: SharedBinding {
            world_id: record.playable.world_id,
            identities: record.playable.identities.iter().map(|x| x.key).collect(),
            chunk: record.playable.world.position,
            profile: record.profile,
            source: record.ledger.source,
            protected_positions: vec![],
        },
    }
}
#[cfg(unix)]
#[test]
fn fresh_rejects_legacy_or_temp_without_creating_marker() -> Result<(), String> {
    for name in [
        "playable.ilpf",
        "survival.ilpf",
        "shared-alpha.ilxf",
        "shared-alpha.ilxf.tmp",
        ".ironleaf-writer.lock",
    ] {
        let dir = fresh_dir()?;
        fs::write(dir.join(name), b"sentinel").map_err(|e| e.to_string())?;
        let failure = SharedStore::open_fresh(inputs(dir.clone()))
            .err()
            .ok_or("collision must refuse")?;
        assert!(failure.store.is_none());
        assert_eq!(
            fs::read(dir.join(name)).map_err(|e| e.to_string())?,
            b"sentinel"
        );
        fs::remove_file(dir.join(name)).map_err(|e| e.to_string())?;
        fs::remove_dir(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn failed_resume_is_never_fresh() -> Result<(), String> {
    let dir = fresh_dir()?;
    let failure = SharedStore::open_resume(inputs(dir.clone()), 1)
        .err()
        .ok_or("missing target must refuse")?;
    assert!(failure.store.is_none());
    assert!(!dir.join("shared-alpha.ilxf").exists());
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(unix)]
#[test]
fn corrupt_resume_after_open_retains_owned_marker_across_drop() -> Result<(), String> {
    let dir = fresh_dir()?;
    fs::write(dir.join("shared-alpha.ilxf"), b"corrupt").map_err(|e| e.to_string())?;
    let failure = SharedStore::open_resume(inputs(dir.clone()), 1)
        .err()
        .ok_or("corrupt must refuse")?;
    assert!(failure.store.is_some());
    drop(failure);
    assert!(dir.join(".ironleaf-writer.lock").is_file());
    // This synthetic test owns the isolated temp directory and removes only its files.
    fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    fs::remove_file(dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(unix)]
#[test]
fn rejected_binding_or_wrong_generation_freezes_and_retains_marker() -> Result<(), String> {
    let dir = fresh_dir()?;
    let fresh = SharedStore::open_fresh(inputs(dir.clone())).map_err(|e| format!("{e:?}"))?;
    let mut record = fixture();
    record.playable.world_id = [7; 16];
    let failed = fresh
        .initialize(record.clone())
        .err()
        .ok_or("binding must refuse")?;
    assert_eq!(failed.initial(), &record);
    drop(failed);
    assert!(dir.join(".ironleaf-writer.lock").is_file());
    fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn valid_fresh_commit_then_explicit_resume_preserves_complete_record() -> Result<(), String> {
    let dir = fresh_dir()?;
    let record = fixture();
    let fresh = SharedStore::open_fresh(inputs(dir.clone())).map_err(|e| format!("{e:?}"))?;
    let bundle = fresh
        .initialize(record.clone())
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(bundle.generation(), 1);
    drop(bundle);
    assert!(dir.join(".ironleaf-writer.lock").is_file());
    // Only this synthetic directory is manually reconciled to test the resume branch.
    fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    let bundle = SharedStore::open_resume(inputs(dir.clone()), 1).map_err(|e| format!("{e:?}"))?;
    assert_eq!(bundle.record(), &record);
    assert_eq!(bundle.generation(), 1);
    drop(bundle);
    assert!(dir.join(".ironleaf-writer.lock").is_file());
    fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    fs::remove_file(dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(unix)]
#[test]
fn target_hardlink_refused_before_marker() -> Result<(), String> {
    let dir = fresh_dir()?;
    let external = fresh_dir()?;
    let source = external.join("owned");
    fs::write(&source, b"synthetic").map_err(|e| e.to_string())?;
    fs::hard_link(&source, dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
    let failure = SharedStore::open_resume(inputs(dir.clone()), 1)
        .err()
        .ok_or("hardlink refuses")?;
    assert!(failure.store.is_none());
    assert!(!dir.join(".ironleaf-writer.lock").exists());
    fs::remove_file(dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
    fs::remove_file(source).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    fs::remove_dir(external).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(not(unix))]
#[test]
fn unsupported_identity_host_refuses_before_marker() -> Result<(), String> {
    let dir = fresh_dir()?;
    let failure = SharedStore::open_fresh(inputs(dir.clone()))
        .err()
        .ok_or("identity unsupported")?;
    assert!(failure.store.is_none());
    assert!(!dir.join(".ironleaf-writer.lock").exists());
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn wrong_epoch_and_bad_profile_keep_lock_and_do_not_refill() -> Result<(), String> {
    for wrong_epoch in [true, false] {
        let dir = fresh_dir()?;
        let fresh = SharedStore::open_fresh(inputs(dir.clone())).map_err(|e| format!("{e:?}"))?;
        let bundle = fresh.initialize(fixture()).map_err(|e| format!("{e:?}"))?;
        drop(bundle);
        fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
        let mut request = inputs(dir.clone());
        if !wrong_epoch {
            request.binding.profile.binding = [9; 16];
        }
        let failure = SharedStore::open_resume(request, if wrong_epoch { 2 } else { 1 })
            .err()
            .ok_or("must refuse")?;
        assert!(failure.store.is_some());
        drop(failure);
        assert!(dir.join(".ironleaf-writer.lock").is_file());
        fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
        fs::remove_file(dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
        fs::remove_dir(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn protected_position_map_mismatch_freezes_before_publication() -> Result<(), String> {
    let dir = fresh_dir()?;
    let mut record = fixture();
    record.profile.protected.push(BlockState(99));
    let mut request = inputs(dir.clone());
    request.binding.profile = record.profile.clone();
    request
        .binding
        .protected_positions
        .push((LocalBlockPos { x: 3, y: 0, z: 0 }, BlockState(99)));
    let fresh = SharedStore::open_fresh(request).map_err(|e| format!("{e:?}"))?;
    let failed = fresh
        .initialize(record)
        .err()
        .ok_or("protected map mismatch")?;
    drop(failed);
    assert!(!dir.join("shared-alpha.ilxf").exists());
    assert!(dir.join(".ironleaf-writer.lock").is_file());
    fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(unix)]
#[test]
fn incompatible_envelope_retains_marker_after_resume() -> Result<(), String> {
    let dir = fresh_dir()?;
    fs::write(dir.join("shared-alpha.ilxf"), b"ILPF\x01\0\0\0\0\0\0\0\x01")
        .map_err(|e| e.to_string())?;
    let failure = SharedStore::open_resume(inputs(dir.clone()), 1)
        .err()
        .ok_or("wrong namespace")?;
    assert!(failure.store.is_some());
    drop(failure);
    assert!(dir.join(".ironleaf-writer.lock").is_file());
    fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    fs::remove_file(dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn independent_resume_bundles_keep_exact_records_and_failure_preserves_snapshot()
-> Result<(), String> {
    let a = fresh_dir()?;
    let b = fresh_dir()?;
    let first = fixture();
    let mut second = fixture();
    second.playable.actors.entries[0].inventory[1] =
        second.playable.actors.entries[0].inventory[41].take();
    for (root, record) in [(&a, &first), (&b, &second)] {
        let fresh = SharedStore::open_fresh(inputs(root.clone())).map_err(|e| format!("{e:?}"))?;
        let bundle = fresh
            .initialize(record.clone())
            .map_err(|e| format!("{e:?}"))?;
        drop(bundle);
        fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    }
    let mut one = SharedStore::open_resume(inputs(a.clone()), 1).map_err(|e| format!("{e:?}"))?;
    let two = SharedStore::open_resume(inputs(b.clone()), 1).map_err(|e| format!("{e:?}"))?;
    assert_eq!(one.record(), &first);
    assert_eq!(two.record(), &second);
    let receipt = one
        .prepare_checkpoint()
        .map_err(|e| format!("{e:?}"))?
        .commit()
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(receipt.generation(), 2);
    assert_eq!(one.generation(), 2);
    assert_eq!(two.generation(), 1);
    assert_eq!(one.record(), &first);
    assert_eq!(two.record(), &second);
    // No API accepts either the other store's snapshot or an old clone.
    // Force an I/O refusal on this exact owner and verify its snapshot and marker.
    fs::remove_file(a.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
    let prepared = one.prepare_checkpoint().map_err(|e| format!("{e:?}"))?;
    assert!(prepared.commit().is_err());
    assert_eq!(one.record(), &first);
    assert_eq!(one.generation(), 2);
    assert!(one.prepare_checkpoint().is_err());
    drop(one);
    drop(two);
    for root in [a, b] {
        assert!(root.join(".ironleaf-writer.lock").is_file());
        fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
        let target = root.join("shared-alpha.ilxf");
        if target.exists() {
            fs::remove_file(target).map_err(|e| e.to_string())?;
        }
        fs::remove_dir(root).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn low_level_persist_advances_owned_snapshot_and_stale_epoch_retains_proposal() -> Result<(), String>
{
    let dir = fresh_dir()?;
    let initial = fixture();
    let fresh = SharedStore::open_fresh(inputs(dir.clone())).map_err(|e| format!("{e:?}"))?;
    let mut bundle = fresh
        .initialize(initial.clone())
        .map_err(|e| format!("{e:?}"))?;
    let mut next = initial.clone();
    next.playable.actors.entries[0].inventory[1] =
        next.playable.actors.entries[0].inventory[41].take();
    let receipt = bundle
        .persist(next.clone(), 1)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(receipt.generation(), 2);
    assert_eq!(bundle.record(), &next);
    let failed = bundle
        .persist(initial.clone(), 1)
        .err()
        .ok_or("stale generation refuses")?;
    assert_eq!(failed.proposed, initial);
    assert_eq!(bundle.generation(), 2);
    assert_eq!(bundle.record(), &next);
    drop(failed);
    drop(bundle);
    assert!(dir.join(".ironleaf-writer.lock").is_file());
    fs::remove_file(dir.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
    fs::remove_file(dir.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn same_generation_changed_record_refuses_both_checkpoint_paths() -> Result<(), String> {
    use ironleaf_storage::host::shared_alpha::SharedError;
    for use_prepared in [false, true] {
        let dir = fresh_dir()?;
        let original = fixture();
        let mut bundle = SharedStore::open_fresh(inputs(dir.clone()))
            .map_err(|e| format!("{e:?}"))?
            .initialize(original.clone())
            .map_err(|e| format!("{e:?}"))?;
        let target = dir.join("shared-alpha.ilxf");
        let marker = dir.join(".ironleaf-writer.lock");
        let bytes = fs::read(&target).map_err(|e| e.to_string())?;
        let mut changed = original.clone();
        changed.ground.tick += 1;
        let mut replacement = bytes[..13].to_vec();
        replacement.extend_from_slice(
            &encode_shared_alpha_record(&changed, limits()).map_err(|e| format!("{e:?}"))?,
        );
        fs::write(&target, &replacement).map_err(|e| e.to_string())?;
        if use_prepared {
            let result = bundle
                .prepare_checkpoint()
                .map_err(|e| format!("{e:?}"))?
                .commit();
            assert!(matches!(result, Err(SharedError::TargetChanged)));
        } else {
            let failure = bundle
                .persist(original.clone(), 1)
                .err()
                .ok_or("changed checkpoint accepted")?;
            assert!(matches!(failure.error, SharedError::TargetChanged));
            assert_eq!(failure.proposed, original);
        }
        assert_eq!(bundle.record(), &original);
        assert_eq!(bundle.generation(), 1);
        assert!(matches!(
            bundle.prepare_checkpoint(),
            Err(SharedError::Frozen)
        ));
        assert_eq!(fs::read(&target).map_err(|e| e.to_string())?, replacement);
        assert!(marker.is_file());
        drop(bundle);
        // Reconcile only the synthetic directory owned by this test.
        fs::remove_file(marker).map_err(|e| e.to_string())?;
        fs::remove_file(target).map_err(|e| e.to_string())?;
        fs::remove_dir(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}
