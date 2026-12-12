//! Bounded original operator application over world edits and host persistence.
//! Caller-owned trusted payload routes and finite assembly check; no authenticated network gameplay.
pub mod candidate_bootstrap;
pub mod candidate_chunk;
pub mod controlled_menu_binding;
pub mod diagnostic_connection;
pub mod gameplay_slice;
pub mod motion_checkpoint;
mod motion_ingress;
pub mod motion_transaction;
pub mod parser;
mod resource_checkpoint;
pub mod runner;
pub mod session_authority;
pub mod session_custody;
pub mod shared_play_ingress;
// The shared loading draft has no production consumer; a real compositor is required.
#[cfg(all(test, unix))]
pub(crate) mod shared_loading;
pub mod slice;
pub mod survival_projection;
use ironleaf_integration::lifecycle::{LifecycleError, UnloadPolicy, UnloadReport};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::{BlockCommand, BlockEvent};
use ironleaf_storage::host::CommitReport;
pub use parser::parse_commands;
pub use runner::{run_commands, run_input};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandLimits {
    pub maximum_input_bytes: usize,
    pub maximum_line_bytes: usize,
    pub maximum_commands: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostCommand {
    Status,
    Create {
        position: ChunkPos,
        default_state: BlockState,
    },
    Load(ChunkPos),
    Edit(BlockCommand),
    Checkpoint,
    Unload(UnloadPolicy),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    InputLimit,
    LineLimit { line: usize },
    CommandLimit,
    NonAscii { line: usize },
    InvalidCommand { line: usize },
    InvalidInteger { line: usize },
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidentStatus {
    pub position: ChunkPos,
    pub revision: u64,
    pub persisted_generation: Option<u64>,
    pub dirty: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOutcome {
    Status(Option<ResidentStatus>),
    Created(ChunkPos),
    Loaded(ChunkPos),
    Edited(BlockEvent),
    Checkpointed(CommitReport),
    Unloaded(UnloadReport),
}
#[derive(Debug)]
pub struct CommandResult {
    pub index: usize,
    pub result: Result<HostOutcome, LifecycleError>,
}
#[derive(Debug)]
pub enum RunError {
    Parse(ParseError),
    CommandLimit,
    OutcomeCapacity,
}
pub mod commands;
pub mod keepalive;
pub mod tick_scheduler;
pub mod uuid_allowlist;
