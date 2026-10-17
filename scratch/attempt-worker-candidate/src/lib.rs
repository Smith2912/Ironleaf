//! Original contained-worker diagnostic; no authentication or admission grant.
#![forbid(unsafe_code)]
mod core;
mod platform;
pub use core::{
    DummyMode, ExitSummary, OutcomeCause, OwnedAttempt, WorkerError, WorkerOutcome, WorkerPool,
};
