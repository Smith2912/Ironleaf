//! Connected operator input/host fixture source: compile only, no execution.
use ironleaf_host::{CommandLimits, HostOutcome, ParseError, RunError, run_input};
use ironleaf_integration::lifecycle::{HostLifecycle, LifecycleError};
use ironleaf_model::BlockPos;
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostStore},
};
use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
struct FixtureRoot(PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        for attempt in 0..32 {
            let path = std::env::temp_dir().join(format!(
                "ironleaf-operator-m8-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("fixture collision bound".into())
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn limits() -> CommandLimits {
    CommandLimits {
        maximum_input_bytes: 4096,
        maximum_line_bytes: 256,
        maximum_commands: 32,
    }
}
fn open(root: &FixtureRoot) -> Result<HostLifecycle, String> {
    let store = HostStore::open(
        &root.0,
        RecordLimits {
            maximum_bytes: 4096,
            maximum_entries: 8,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    Ok(HostLifecycle::new(store, 8))
}

#[test]
fn operator_text_connects_edit_checkpoint_dirty_unload_and_reload() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root)?;
    let results = run_input(
        &mut lifecycle,
        b"create -1 0 0\nedit -1 -64 0 0 7\ncheckpoint\nstatus\nunload clean\nstatus\n",
        limits(),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(results.len(), 6);
    assert!(
        results
            .iter()
            .enumerate()
            .all(|(index, result)| result.index == index)
    );
    assert!(matches!(results[0].result, Ok(HostOutcome::Created(_))));
    assert!(matches!(results[1].result, Ok(HostOutcome::Edited(event)) if event.tick == 1));
    let Ok(HostOutcome::Checkpointed(report)) = results[2].result else {
        return Err("missing checkpoint report".into());
    };
    assert_eq!(report.generation, 1);
    assert!(
        matches!(results[3].result, Ok(HostOutcome::Status(Some(status))) if status.persisted_generation == Some(1) && status.revision == 1 && status.dirty == (report.durability == Durability::DirectoryUnconfirmed))
    );
    if report.durability == Durability::DirectoryUnconfirmed {
        assert!(matches!(
            results[4].result,
            Err(LifecycleError::DirtyResident)
        ));
        assert!(matches!(results[5].result, Ok(HostOutcome::Status(Some(status))) if status.dirty));
    } else {
        assert!(
            matches!(results[4].result, Ok(HostOutcome::Unloaded(report)) if !report.discarded_dirty)
        );
        assert!(matches!(results[5].result, Ok(HostOutcome::Status(None))));
    }
    let next = run_input(
        &mut lifecycle,
        b"unload discard\nload -1 0\nstatus",
        limits(),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(next[1].result, Ok(HostOutcome::Loaded(_))));
    assert!(
        matches!(next[2].result, Ok(HostOutcome::Status(Some(status))) if !status.dirty && status.persisted_generation == Some(1))
    );
    assert_eq!(
        lifecycle
            .resident()
            .ok_or("missing reload")?
            .block(BlockPos {
                x: -1,
                y: -64,
                z: 0
            })
            .map_err(|e| format!("{e:?}"))?
            .0,
        7
    );
    match lifecycle.finish() {
        Ok(store) => drop(store),
        Err(blocked) => {
            let _owner = blocked.lifecycle;
            return Err("clean finish blocked".into());
        }
    }
    Ok(())
}

#[test]
fn invalid_suffix_and_batch_limits_leave_caller_owner_unchanged() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root)?;
    assert!(matches!(
        run_input(
            &mut lifecycle,
            b"create 0 0 0\nedit 0 0 0 0 1\ninvalid",
            limits()
        ),
        Err(RunError::Parse(ParseError::InvalidCommand { line: 3 }))
    ));
    assert!(lifecycle.resident().is_none());
    assert!(!root.0.join("chunk_0_0.ilcf").exists());
    run_input(&mut lifecycle, b"create 0 0 0", limits()).map_err(|e| format!("{e:?}"))?;
    let before = lifecycle
        .prepare_checkpoint()
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        run_input(
            &mut lifecycle,
            b"edit 0 0 0 0 1\nunload discard\n",
            CommandLimits {
                maximum_commands: 1,
                ..limits()
            }
        ),
        Err(RunError::Parse(ParseError::CommandLimit))
    ));
    assert_eq!(
        lifecycle
            .prepare_checkpoint()
            .map_err(|e| format!("{e:?}"))?,
        before
    );
    assert!(matches!(
        run_input(&mut lifecycle, b"edit 0 0 0 0 1\nstatus\0", limits()),
        Err(RunError::Parse(ParseError::InvalidCommand { line: 2 }))
    ));
    assert_eq!(
        lifecycle
            .prepare_checkpoint()
            .map_err(|e| format!("{e:?}"))?,
        before
    );
    let mut lifecycle = match lifecycle.finish() {
        Err(blocked) => blocked.lifecycle,
        Ok(_) => return Err("dirty finish unexpectedly succeeded".into()),
    };
    assert_eq!(
        lifecycle
            .prepare_checkpoint()
            .map_err(|e| format!("{e:?}"))?,
        before
    );
    let result =
        run_input(&mut lifecycle, b"unload discard", limits()).map_err(|e| format!("{e:?}"))?;
    assert!(
        matches!(result[0].result, Ok(HostOutcome::Unloaded(report)) if report.discarded_dirty)
    );
    Ok(())
}
