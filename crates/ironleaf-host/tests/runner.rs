//! Independently authored runner fixtures; compile only, never execute I/O here.
use ironleaf_host::{
    CommandLimits, HostCommand, HostOutcome, RunError,
    runner::{run_commands, run_input},
};
use ironleaf_integration::lifecycle::{HostLifecycle, LifecycleError, UnloadPolicy};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{BlockCommand, BlockOutcome, WorldOperation};
use ironleaf_storage::{
    RecordLimits,
    host::{Durability, HostStore},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const CHUNK: ChunkPos = ChunkPos { x: -1, z: 1 };
const POSITION: BlockPos = BlockPos {
    x: -1,
    y: -64,
    z: 16,
};
const RECORD_LIMITS: RecordLimits = RecordLimits {
    maximum_bytes: 4096,
    maximum_entries: 8,
};

struct FixtureRoot(PathBuf);
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        for attempt in 0..32 {
            let root = std::env::temp_dir().join(format!(
                "ironleaf-runner-m8-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Ok(Self(root)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.to_string()),
            }
        }
        Err("fixture directory collision bound exhausted".into())
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn target(&self) -> PathBuf {
        self.0.join("chunk_-1_1.ilcf")
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn open(root: &FixtureRoot, entry_limit: usize) -> Result<HostLifecycle, String> {
    Ok(HostLifecycle::new(
        HostStore::open(root.path(), RECORD_LIMITS).map_err(show)?,
        entry_limit,
    ))
}
fn edit(expected: u32, replacement: u32) -> HostCommand {
    HostCommand::Edit(BlockCommand {
        position: POSITION,
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    })
}
fn command_limits() -> CommandLimits {
    CommandLimits {
        maximum_input_bytes: 4096,
        maximum_line_bytes: 256,
        maximum_commands: 32,
    }
}

#[test]
fn serial_results_continue_after_errors_and_preserve_edit_failure_events() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 0)?;
    let commands = [
        HostCommand::Status,
        edit(0, 7),
        HostCommand::Create {
            position: CHUNK,
            default_state: BlockState(0),
        },
        edit(0, 7),
        HostCommand::Status,
        HostCommand::Unload(UnloadPolicy::RequireClean),
        HostCommand::Unload(UnloadPolicy::DiscardDirty),
        HostCommand::Status,
    ];
    let results = run_commands(&mut lifecycle, &commands, 8).map_err(show)?;
    assert_eq!(results.len(), commands.len());
    assert!(
        results
            .iter()
            .enumerate()
            .all(|(index, result)| result.index == index)
    );
    assert!(matches!(&results[0].result, Ok(HostOutcome::Status(None))));
    assert!(matches!(
        &results[1].result,
        Err(LifecycleError::NoResident)
    ));
    assert!(matches!(&results[2].result, Ok(HostOutcome::Created(position)) if *position == CHUNK));
    assert!(
        matches!(&results[3].result, Ok(HostOutcome::Edited(event)) if event.tick == 1 && event.outcome == BlockOutcome::WorldFailure {
            operation: WorldOperation::Write, error: WorldError::Capacity,
        })
    );
    assert!(
        matches!(&results[4].result, Ok(HostOutcome::Status(Some(status))) if status.revision == 0 && status.dirty && status.persisted_generation.is_none())
    );
    assert!(matches!(
        &results[5].result,
        Err(LifecycleError::DirtyResident)
    ));
    assert!(
        matches!(&results[6].result, Ok(HostOutcome::Unloaded(report)) if report.discarded_dirty)
    );
    assert!(matches!(&results[7].result, Ok(HostOutcome::Status(None))));
    assert!(!root.target().exists());
    Ok(())
}

#[test]
fn connected_checkpoint_unload_acknowledgment_and_reload_remain_explicit() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 8)?;
    let commands = [
        HostCommand::Status,
        edit(0, 9),
        HostCommand::Create {
            position: CHUNK,
            default_state: BlockState(0),
        },
        edit(0, 7),
        edit(0, 9),
        HostCommand::Checkpoint,
        HostCommand::Unload(UnloadPolicy::RequireClean),
        HostCommand::Unload(UnloadPolicy::DiscardDirty),
        HostCommand::Load(CHUNK),
    ];
    let results = run_commands(&mut lifecycle, &commands, 9).map_err(show)?;
    assert!(matches!(
        &results[1].result,
        Err(LifecycleError::NoResident)
    ));
    assert!(
        matches!(&results[3].result, Ok(HostOutcome::Edited(event)) if event.tick == 1 && event.outcome == BlockOutcome::Applied { previous: BlockState(0), current: BlockState(7) })
    );
    assert!(
        matches!(&results[4].result, Ok(HostOutcome::Edited(event)) if event.tick == 2 && event.outcome == BlockOutcome::Conflict { expected: BlockState(0), actual: BlockState(7) })
    );
    let report = match &results[5].result {
        Ok(HostOutcome::Checkpointed(report)) => *report,
        other => return Err(format!("unexpected checkpoint outcome: {other:?}")),
    };
    assert_eq!(report.generation, 1);
    if report.durability == Durability::DirectoryUnconfirmed {
        assert!(matches!(
            &results[6].result,
            Err(LifecycleError::DirtyResident)
        ));
        assert!(
            matches!(&results[7].result, Ok(HostOutcome::Unloaded(report)) if report.discarded_dirty)
        );
    } else {
        assert!(
            matches!(&results[6].result, Ok(HostOutcome::Unloaded(report)) if !report.discarded_dirty)
        );
        assert!(matches!(
            &results[7].result,
            Err(LifecycleError::NoResident)
        ));
    }
    assert!(matches!(&results[8].result, Ok(HostOutcome::Loaded(position)) if *position == CHUNK));
    let owner = lifecycle.resident().ok_or("missing loaded resident")?;
    assert_eq!(owner.block(POSITION), Ok(BlockState(7)));
    assert_eq!(owner.persisted_generation(), Some(1));
    assert!(!owner.is_dirty());
    assert!(root.target().exists());
    lifecycle.unload(UnloadPolicy::RequireClean).map_err(show)?;
    Ok(())
}

#[test]
fn whole_batch_count_and_invalid_suffix_preflights_preserve_owner_and_disk() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 8)?;
    lifecycle.create_empty(CHUNK, BlockState(0)).map_err(show)?;
    let before = lifecycle.prepare_checkpoint().map_err(show)?;
    assert!(matches!(
        run_commands(&mut lifecycle, &[edit(0, 1), HostCommand::Checkpoint], 1),
        Err(RunError::CommandLimit)
    ));
    assert_eq!(lifecycle.prepare_checkpoint().map_err(show)?, before);
    assert!(!root.target().exists());
    // A valid mutation prefix must never execute when its later line is invalid.
    let input = b"edit -1 -64 16 0 7\nnot-a-command\n";
    assert!(matches!(
        run_input(&mut lifecycle, input, command_limits()),
        Err(RunError::Parse(_))
    ));
    assert_eq!(lifecycle.prepare_checkpoint().map_err(show)?, before);
    assert_eq!(
        lifecycle
            .resident()
            .ok_or("missing resident")?
            .block(POSITION),
        Ok(BlockState(0))
    );
    assert!(!root.target().exists());
    let results = run_commands(&mut lifecycle, &[edit(0, 7)], 1).map_err(show)?;
    assert!(matches!(&results[0].result, Ok(HostOutcome::Edited(event)) if event.tick == 1));
    lifecycle.unload(UnloadPolicy::DiscardDirty).map_err(show)?;
    Ok(())
}

#[test]
fn parsed_status_empty_batches_and_error_followed_by_status_are_ordered() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut lifecycle = open(&root, 8)?;
    assert!(
        run_commands(&mut lifecycle, &[], 0)
            .map_err(show)?
            .is_empty()
    );
    assert!(
        run_input(&mut lifecycle, b"", command_limits())
            .map_err(show)?
            .is_empty()
    );
    let results = run_input(
        &mut lifecycle,
        b"status\nload -1 1\nstatus\n",
        command_limits(),
    )
    .map_err(show)?;
    assert_eq!(results.len(), 3);
    assert!(matches!(&results[0].result, Ok(HostOutcome::Status(None))));
    assert!(matches!(
        &results[1].result,
        Err(LifecycleError::MissingChunk)
    ));
    assert!(matches!(&results[2].result, Ok(HostOutcome::Status(None))));
    assert_eq!(
        results
            .iter()
            .map(|result| result.index)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(lifecycle.resident().is_none());
    assert!(!root.target().exists());
    Ok(())
}
