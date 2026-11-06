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
    let receipt = bundle
        .persist(value.clone(), 1)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(receipt.generation(), 2);
    assert_eq!(bundle.generation(), 2);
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
