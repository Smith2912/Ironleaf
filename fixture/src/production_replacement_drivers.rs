//! Compile-only preparation for four production-path replacement drivers.
//!
//! This module constructs the exact production assembly and predeclared session
//! plan. It performs no I/O and supplies no runtime or qualification evidence.
use ironleaf_cipher_cutover_candidate::SessionPlan;
use ironleaf_host::{
    candidate_bootstrap::CandidateBootstrap,
    diagnostic_connection::{
        BoundedConnection, BoundedObservation, DiagnosticError, DiagnosticProgress,
    },
};
use ironleaf_java::configuration_exchange::ConfigurationExchange;
use ironleaf_native_offline_candidate::NativeDuplexUsage;
use ironleaf_playtest_host::session_pipeline::BoundedEncryptedTransport;
use ironleaf_playtest_host::session_pipeline::CipherUsageWitness;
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

pub struct ProductionReplacementDriver<'a> {
    case: ReplacementCase,
    connection: BoundedConnection<BoundedEncryptedTransport<'a>>,
    initial_nonce: [u8; 16],
    initial_usage: NativeDuplexUsage,
    usage: NativeDuplexUsage,
    usage_witness: CipherUsageWitness,
    initial_pending_writes: usize,
    saw_usage_advance: bool,
    saw_configuration_complete: bool,
    saw_play: bool,
    saw_keepalive: bool,
    saw_quiesced: bool,
    saw_final_disconnect: bool,
    saw_early_refusal: bool,
    saw_pending_output_fault: bool,
}

impl<'a> ProductionReplacementDriver<'a> {
    pub fn new(
        case: ReplacementCase,
        connection: BoundedConnection<BoundedEncryptedTransport<'a>>,
    ) -> Result<Self, String> {
        let transport = connection
            .transport()
            .ok_or("replacement connection already closed")?;
        let initial_nonce = transport.session_nonce().map_err(show)?;
        let usage = transport.cipher_usage().map_err(show)?;
        let usage_witness = transport.usage_witness();
        let initial_pending_writes = transport.pending_writes();
        let mut driver = Self {
            case,
            connection,
            initial_nonce,
            initial_usage: usage,
            usage,
            usage_witness,
            initial_pending_writes,
            saw_usage_advance: false,
            saw_configuration_complete: false,
            saw_play: false,
            saw_keepalive: false,
            saw_quiesced: false,
            saw_final_disconnect: false,
            saw_early_refusal: false,
            saw_pending_output_fault: false,
        };
        driver.record()?;
        Ok(driver)
    }

    fn record(&mut self) -> Result<(), String> {
        let observation = self.connection.observation();
        self.saw_configuration_complete |= observation.configuration_phase
            == ironleaf_java::configuration_exchange::ExchangePhase::CandidateComplete;
        self.saw_play |= observation.play_started && observation.ready_for_actions;
        self.saw_keepalive |= observation.keepalives_accepted != 0;
        if let Some(transport) = self.connection.transport()
            && transport.session_nonce().map_err(show)? != self.initial_nonce
        {
            return Err("replacement session nonce changed".into());
        }
        let next = self.usage_witness.get();
        if !usage_monotonic(self.usage, next) {
            return Err("replacement cipher usage regressed".into());
        }
        self.saw_usage_advance |= usage_advanced(self.initial_usage, next);
        self.usage = next;
        Ok(())
    }

    pub fn observation(&self) -> BoundedObservation {
        self.connection.observation()
    }

    pub fn poll(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        let result = self.connection.poll();
        if result.is_ok() {
            // Recording is fallible only on custody invariant failure. Closing
            // converts that invariant failure into the driver's terminal state.
            if self.record().is_err() {
                self.connection.close();
                return Err(DiagnosticError::Transport);
            }
        }
        result
    }

    pub fn tick(&mut self) -> Result<bool, DiagnosticError> {
        let result = self.connection.tick();
        if result.is_ok() && self.record().is_err() {
            self.connection.close();
            return Err(DiagnosticError::Transport);
        }
        result
    }

    pub fn expect_early_input_refusal(&mut self) -> Result<(), String> {
        if self.case != ReplacementCase::EarlyConfigurationInput
            || self.connection.observation().configuration_phase
                == ironleaf_java::configuration_exchange::ExchangePhase::CandidateComplete
        {
            return Err("early-input driver entered after configuration".into());
        }
        match self.connection.poll() {
            Err(DiagnosticError::EarlyInput)
                if self.connection.is_closed() && !self.connection.observation().play_started =>
            {
                self.saw_early_refusal = true;
                Ok(())
            }
            _ => Err("early configuration input was not refused exactly".into()),
        }
    }

    pub fn expect_pending_output_fault(&mut self) -> Result<(), String> {
        let pending_writes = self
            .connection
            .transport()
            .ok_or("pending-output connection already closed")?
            .pending_writes();
        if self.case != ReplacementCase::PendingOutputFault
            || self.connection.observation().pending_output_bytes == 0
            || pending_writes <= self.initial_pending_writes
        {
            return Err("pending-output fault lacked retained output".into());
        }
        match self.connection.poll() {
            Err(DiagnosticError::Transport) if self.connection.is_closed() => {
                self.saw_pending_output_fault = true;
                Ok(())
            }
            _ => Err("pending-output transport fault was not terminal".into()),
        }
    }

    pub fn poll_quiesce(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        let result = self.connection.poll_quiesce();
        if matches!(result, Ok(DiagnosticProgress::Quiesced)) {
            self.saw_quiesced = true;
        }
        if result.is_ok() && self.record().is_err() {
            self.connection.close();
            return Err(DiagnosticError::Transport);
        }
        result
    }

    pub fn poll_final_disconnect(&mut self, frame: &[u8]) -> Result<bool, DiagnosticError> {
        if !self.saw_quiesced {
            return Err(DiagnosticError::ShutdownFrame);
        }
        let result = self.connection.poll_shutdown_frame(frame);
        if matches!(result, Ok(true)) {
            self.saw_final_disconnect = true;
        }
        if result.is_ok() && self.record().is_err() {
            self.connection.close();
            return Err(DiagnosticError::Transport);
        }
        result
    }

    #[allow(clippy::result_large_err)]
    pub fn into_world_handoff(self) -> Result<ReplacementWorldHandoff, String> {
        let complete = match self.case {
            ReplacementCase::FullSession => {
                self.saw_configuration_complete
                    && self.saw_play
                    && self.saw_keepalive
                    && self.saw_quiesced
                    && self.saw_final_disconnect
            }
            ReplacementCase::EarlyConfigurationInput => self.saw_early_refusal,
            ReplacementCase::PendingOutputFault => self.saw_pending_output_fault,
            ReplacementCase::EncryptedContinuation => {
                self.saw_configuration_complete
                    && self.saw_play
                    && self.saw_usage_advance
                    && self.saw_quiesced
                    && self.saw_final_disconnect
            }
        };
        if !complete {
            return Err("replacement observations incomplete".into());
        }
        let editor = self
            .connection
            .into_world_editor()
            .map_err(|_| "replacement world handback rejected".to_string())?;
        Ok(ReplacementWorldHandoff {
            case: self.case,
            editor,
        })
    }
}

fn usage_monotonic(previous: NativeDuplexUsage, next: NativeDuplexUsage) -> bool {
    next.incoming().updates() >= previous.incoming().updates()
        && next.incoming().bytes() >= previous.incoming().bytes()
        && next.outgoing().updates() >= previous.outgoing().updates()
        && next.outgoing().bytes() >= previous.outgoing().bytes()
}

fn usage_advanced(previous: NativeDuplexUsage, next: NativeDuplexUsage) -> bool {
    (next.incoming().updates() > previous.incoming().updates()
        || next.incoming().bytes() > previous.incoming().bytes())
        && (next.outgoing().updates() > previous.outgoing().updates()
            || next.outgoing().bytes() > previous.outgoing().bytes())
}

pub struct ReplacementWorldHandoff {
    case: ReplacementCase,
    editor: ironleaf_integration::edit_owner::ChunkEditor,
}

pub struct CompletedReplacement {
    pub case: ReplacementCase,
    pub parts: ironleaf_integration::world_checkpoint::WorldCheckpointParts,
}

impl ReplacementWorldHandoff {
    /// Binds the exact returned editor to the production terminal checkpoint.
    /// Calling this performs real filesystem I/O and belongs only to the later
    /// separately authorized runtime qualification phase.
    #[allow(clippy::result_large_err)]
    pub fn checkpoint_terminal(
        self,
        store: ironleaf_playtest_host::world_session::TerminalStore,
        namespace: [u8; 16],
        epoch: Option<u64>,
        deadline: Instant,
    ) -> Result<CompletedReplacement, ironleaf_playtest_host::world_session::TerminalBlocked> {
        let parts = ironleaf_playtest_host::world_session::checkpoint_terminal(
            store,
            self.editor,
            namespace,
            epoch,
            deadline,
        )?;
        Ok(CompletedReplacement {
            case: self.case,
            parts,
        })
    }
}

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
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
