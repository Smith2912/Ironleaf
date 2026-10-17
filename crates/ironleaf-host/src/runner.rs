//! Ordered original operator commands over a caller-owned host lifecycle.
use crate::{
    CommandLimits, CommandResult, HostCommand, HostOutcome, ResidentStatus, RunError,
    parser::parse_commands,
};
use ironleaf_integration::lifecycle::{HostLifecycle, LifecycleError};

fn execute(
    lifecycle: &mut HostLifecycle,
    command: HostCommand,
) -> Result<HostOutcome, LifecycleError> {
    match command {
        HostCommand::Status => Ok(HostOutcome::Status(lifecycle.resident().map(|editor| {
            ResidentStatus {
                position: editor.position(),
                revision: editor.revision(),
                persisted_generation: editor.persisted_generation(),
                dirty: editor.is_dirty(),
            }
        }))),
        HostCommand::Create {
            position,
            default_state,
        } => {
            lifecycle.create_empty(position, default_state)?;
            Ok(HostOutcome::Created(position))
        }
        HostCommand::Load(position) => {
            lifecycle.load(position)?;
            Ok(HostOutcome::Loaded(position))
        }
        HostCommand::Edit(command) => lifecycle.apply(command).map(HostOutcome::Edited),
        HostCommand::Checkpoint => {
            let prepared = lifecycle.prepare_checkpoint()?;
            lifecycle
                .checkpoint(&prepared)
                .map(HostOutcome::Checkpointed)
        }
        HostCommand::Unload(policy) => lifecycle.unload(policy).map(HostOutcome::Unloaded),
    }
}

/// Preflights whole-batch count and actual outcome reservation before any action.
/// Accepted batches execute serially and retain one indexed result per command,
/// continuing after lifecycle errors. This is not a whole-batch transaction.
pub fn run_commands(
    lifecycle: &mut HostLifecycle,
    commands: &[HostCommand],
    maximum_commands: usize,
) -> Result<Vec<CommandResult>, RunError> {
    if commands.len() > maximum_commands {
        return Err(RunError::CommandLimit);
    }
    let mut results = Vec::new();
    results
        .try_reserve_exact(commands.len())
        .map_err(|_| RunError::OutcomeCapacity)?;
    for (index, &command) in commands.iter().enumerate() {
        results.push(CommandResult {
            index,
            result: execute(lifecycle, command),
        });
    }
    Ok(results)
}

/// Parses the entire input before calling any lifecycle operation. Invalid later
/// lines cannot execute valid earlier lines. The caller retains lifecycle ownership
/// on every return; no finish, implicit save, unload or automatic retry occurs.
pub fn run_input(
    lifecycle: &mut HostLifecycle,
    input: &[u8],
    limits: CommandLimits,
) -> Result<Vec<CommandResult>, RunError> {
    let maximum_commands = limits.maximum_commands;
    let commands = parse_commands(input, limits).map_err(RunError::Parse)?;
    run_commands(lifecycle, &commands, maximum_commands)
}
