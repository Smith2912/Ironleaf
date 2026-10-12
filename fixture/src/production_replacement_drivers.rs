//! Compile-only preparation for four production-path replacement drivers.
//!
//! This module constructs the exact production assembly and predeclared session
//! plan. It performs no I/O and supplies no runtime or qualification evidence.
use ironleaf_cipher_cutover_candidate::SessionPlan;
use ironleaf_host::candidate_bootstrap::CandidateBootstrap;
use ironleaf_java::configuration_exchange::ConfigurationExchange;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplacementCase {
    FullSession,
    EarlyConfigurationInput,
    PendingOutputFault,
    EncryptedContinuation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequiredObservation {
    ConfigurationPlayKeepaliveCheckpointFinalDisconnect,
    EarlyInputRefusedBeforePlay,
    PendingOutputFaultReturnsWorldForTerminalCheckpoint,
    SameNonceBoundedSessionQuiescesAndDisconnects,
}

pub struct PreparedReplacement {
    pub case: ReplacementCase,
    pub required: RequiredObservation,
    pub configuration: ConfigurationExchange,
    pub bootstrap: CandidateBootstrap,
    pub plan: SessionPlan,
}

pub fn prepare(
    case: ReplacementCase,
    auth_deadline: Instant,
    whole_deadline: Instant,
) -> Result<PreparedReplacement, String> {
    if auth_deadline >= whole_deadline {
        return Err("replacement deadlines are not ordered".into());
    }
    let (configuration, bootstrap) = ironleaf_playtest_host::assembly::assemble()?;
    let plan = ironleaf_playtest_host::assembly::session_plan(
        auth_deadline,
        whole_deadline,
        &configuration,
        &bootstrap,
    )?;
    let required = match case {
        ReplacementCase::FullSession => {
            RequiredObservation::ConfigurationPlayKeepaliveCheckpointFinalDisconnect
        }
        ReplacementCase::EarlyConfigurationInput => {
            RequiredObservation::EarlyInputRefusedBeforePlay
        }
        ReplacementCase::PendingOutputFault => {
            RequiredObservation::PendingOutputFaultReturnsWorldForTerminalCheckpoint
        }
        ReplacementCase::EncryptedContinuation => {
            RequiredObservation::SameNonceBoundedSessionQuiescesAndDisconnects
        }
    };
    Ok(PreparedReplacement {
        case,
        required,
        configuration,
        bootstrap,
        plan,
    })
}
