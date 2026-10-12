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
    uuid_allowlist::UuidAllowlist,
};
use ironleaf_java::configuration_exchange::ConfigurationExchange;
use ironleaf_native_offline_candidate::{NativeDuplexUsage, NativeLogin};
use ironleaf_playtest_host::session_pipeline::BoundedEncryptedTransport;
use ironleaf_playtest_host::session_pipeline::CipherUsageWitness;
use std::{
    net::TcpStream,
    time::{Duration, Instant},
};

use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::{HelloStep, ListenerSessionOwner, PendingSocketLogin};

const MAXIMUM_POLLS: usize = 4096;
const POLL_PAUSE: Duration = Duration::from_millis(5);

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
        let before = self.connection.observation();
        if self.case != ReplacementCase::EarlyConfigurationInput
            || before.configuration_phase
                != ironleaf_java::configuration_exchange::ExchangePhase::SendingOffer
            || before.play_started
            || before.ready_for_actions
            || before.actions != 0
            || before.pending_output_bytes == 0
            || before.closed
            || self.connection.bootstrap().queued_bootstrap()
                != ironleaf_host::candidate_bootstrap::BOOTSTRAP_PACKETS
        {
            return Err("early-input driver entered outside the initial offer boundary".into());
        }
        match self.connection.poll() {
            Err(DiagnosticError::Configuration(
                ironleaf_java::configuration_exchange::ExchangeError::UnexpectedPacket,
            )) => {
                let after = self.connection.observation();
                if after.configuration_phase
                    != ironleaf_java::configuration_exchange::ExchangePhase::SendingOffer
                    || after.play_started
                    || after.ready_for_actions
                    || after.actions != 0
                    || after.pending_output_bytes != before.pending_output_bytes
                    || !after.closed
                    || self.connection.bootstrap().queued_bootstrap()
                        != ironleaf_host::candidate_bootstrap::BOOTSTRAP_PACKETS
                {
                    return Err("early configuration refusal changed guarded state".into());
                }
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

#[derive(Debug)]
pub enum ReplacementExecutionError {
    Source(String),
    Terminal(Box<ironleaf_playtest_host::world_session::TerminalBlocked>),
}

impl From<String> for ReplacementExecutionError {
    fn from(error: String) -> Self {
        Self::Source(error)
    }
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

/// Bind the prepared finite plan before Hello/KEY processing, retain the same
/// socket/auth/cipher owner through the production bounded session, drive one
/// reviewed replacement sequence, and consume its returned editor in the
/// production terminal checkpoint. This is executable fixture source; invoking
/// it performs native, network, service and filesystem I/O and therefore belongs
/// only to a separately authorized closed qualification run.
#[allow(clippy::too_many_arguments)]
pub async fn run_prepared_replacement(
    prepared: PreparedReplacement,
    stream: TcpStream,
    login: NativeLogin,
    cancellation: Cancellation,
    listener: &ListenerSessionOwner,
    pending_output_observed: impl FnOnce() -> Result<(), String>,
    membership: &UuidAllowlist,
    store: ironleaf_playtest_host::world_session::TerminalStore,
    namespace: [u8; 16],
    epoch: Option<u64>,
    terminal_deadline: Instant,
) -> Result<CompletedReplacement, ReplacementExecutionError> {
    let PreparedReplacement {
        case,
        required: _,
        configuration,
        bootstrap,
        plan,
    } = prepared;
    let auth_deadline = plan.auth_deadline();
    let whole_deadline = plan.whole_deadline();
    if terminal_deadline != whole_deadline {
        return Err(source(
            "terminal deadline differs from the preinstalled plan",
        ));
    }

    let mut pending =
        PendingSocketLogin::new_with_plan(stream, login, plan, cancellation.clone(), listener)
            .map_err(show_source)?;
    let mut hello_ready = false;
    for _ in 0..MAXIMUM_POLLS {
        if Instant::now() >= auth_deadline {
            return Err(source("replacement Hello deadline expired"));
        }
        match pending.poll_hello().map_err(show_source)? {
            HelloStep::Parsed => {
                hello_ready = true;
                break;
            }
            HelloStep::Pending => pause_until(auth_deadline).await,
        }
    }
    if !hello_ready {
        return Err(source("replacement Hello poll budget exhausted"));
    }

    let mut owner = pending.into_auth().map_err(show_source)?;
    let mut cipher_ready = false;
    for _ in 0..MAXIMUM_POLLS {
        if Instant::now() >= auth_deadline {
            owner.transport_fault();
            return Err(source("replacement authentication deadline expired"));
        }
        let step = owner.poll_io().map_err(show_source)?;
        if step.closed {
            return Err(source("replacement authentication socket closed"));
        }
        if step.cipher_ready {
            cipher_ready = true;
            break;
        }
        pause_until(auth_deadline).await;
    }
    if !cipher_ready {
        owner.transport_fault();
        return Err(source("replacement authentication poll budget exhausted"));
    }

    let connection = ironleaf_playtest_host::session_pipeline::run_bounded(
        &mut owner,
        configuration,
        bootstrap,
        membership,
    )
    .await
    .map_err(show_source)?;
    let mut driver = ProductionReplacementDriver::new(case, connection)?;
    match case {
        ReplacementCase::EarlyConfigurationInput => driver.expect_early_input_refusal()?,
        ReplacementCase::PendingOutputFault => {
            drive_pending_output_fault(&mut driver, whole_deadline, pending_output_observed).await?
        }
        ReplacementCase::FullSession => {
            drive_full_session(&mut driver, whole_deadline).await?;
            drive_terminal_disconnect(&mut driver, whole_deadline).await?;
        }
        ReplacementCase::EncryptedContinuation => {
            drive_encrypted_continuation(&mut driver, whole_deadline).await?;
            drive_terminal_disconnect(&mut driver, whole_deadline).await?;
        }
    }

    let handoff = driver.into_world_handoff()?;
    drop(owner);
    handoff
        .checkpoint_terminal(store, namespace, epoch, terminal_deadline)
        .map_err(|blocked| ReplacementExecutionError::Terminal(Box::new(blocked)))
}

async fn drive_full_session(
    driver: &mut ProductionReplacementDriver<'_>,
    deadline: Instant,
) -> Result<(), ReplacementExecutionError> {
    for _ in 0..MAXIMUM_POLLS {
        require_fresh(deadline, "full-session deadline expired")?;
        let progress = driver.poll().map_err(show_source)?;
        let observation = driver.observation();
        if observation.configuration_phase
            == ironleaf_java::configuration_exchange::ExchangePhase::CandidateComplete
            && observation.play_started
            && observation.ready_for_actions
            && observation.keepalives_accepted != 0
        {
            return Ok(());
        }
        if matches!(
            progress,
            DiagnosticProgress::Closed | DiagnosticProgress::Quiesced
        ) {
            return Err(source("full session closed before required observations"));
        }
        pause_until(deadline).await;
    }
    Err(source("full-session poll budget exhausted"))
}

async fn drive_encrypted_continuation(
    driver: &mut ProductionReplacementDriver<'_>,
    deadline: Instant,
) -> Result<(), ReplacementExecutionError> {
    let mut model_tick = false;
    for _ in 0..MAXIMUM_POLLS {
        require_fresh(deadline, "encrypted-continuation deadline expired")?;
        let progress = driver.poll().map_err(show_source)?;
        let observation = driver.observation();
        if !model_tick
            && observation.play_started
            && observation.ready_for_actions
            && observation.actions >= 2
        {
            match driver.tick() {
                Ok(scheduled) => model_tick |= scheduled,
                Err(DiagnosticError::Bootstrap(
                    ironleaf_host::candidate_bootstrap::BootstrapError::OutputPending,
                )) => {}
                Err(error) => return Err(show_source(error)),
            }
        }
        if observation.configuration_phase
            == ironleaf_java::configuration_exchange::ExchangePhase::CandidateComplete
            && observation.play_started
            && observation.ready_for_actions
            && observation.actions >= 2
            && model_tick
            && observation.pending_output_bytes == 0
        {
            return Ok(());
        }
        if matches!(
            progress,
            DiagnosticProgress::Closed | DiagnosticProgress::Quiesced
        ) {
            return Err(source(
                "encrypted continuation closed before required observations",
            ));
        }
        pause_until(deadline).await;
    }
    Err(source("encrypted-continuation poll budget exhausted"))
}

async fn drive_pending_output_fault(
    driver: &mut ProductionReplacementDriver<'_>,
    deadline: Instant,
    pending_output_observed: impl FnOnce() -> Result<(), String>,
) -> Result<(), ReplacementExecutionError> {
    let mut pending_output_observed = Some(pending_output_observed);
    for _ in 0..MAXIMUM_POLLS {
        require_fresh(deadline, "pending-output deadline expired")?;
        let progress = driver.poll().map_err(show_source)?;
        let pending_writes = driver
            .connection
            .transport()
            .ok_or_else(|| source("pending-output transport closed before backpressure"))?
            .pending_writes();
        if driver.connection.observation().pending_output_bytes != 0
            && pending_writes > driver.initial_pending_writes
        {
            pending_output_observed
                .take()
                .ok_or_else(|| source("pending-output observation signalled twice"))?()
            .map_err(ReplacementExecutionError::Source)?;
            break;
        }
        if matches!(
            progress,
            DiagnosticProgress::Closed | DiagnosticProgress::Quiesced
        ) {
            return Err(source("pending-output case closed before retained output"));
        }
        pause_until(deadline).await;
    }
    if pending_output_observed.is_some() {
        return Err(source("pending-output poll budget exhausted"));
    }
    for _ in 0..MAXIMUM_POLLS {
        require_fresh(deadline, "pending-output fault deadline expired")?;
        match driver.poll() {
            Err(DiagnosticError::Transport) if driver.connection.is_closed() => {
                driver.saw_pending_output_fault = true;
                return Ok(());
            }
            Ok(DiagnosticProgress::Closed | DiagnosticProgress::Quiesced) => {
                return Err(source("pending-output case closed without transport fault"));
            }
            Ok(_) => pause_until(deadline).await,
            Err(error) => return Err(show_source(error)),
        }
    }
    Err(source("pending-output fault poll budget exhausted"))
}

async fn drive_terminal_disconnect(
    driver: &mut ProductionReplacementDriver<'_>,
    deadline: Instant,
) -> Result<(), ReplacementExecutionError> {
    let drain_deadline = (Instant::now() + Duration::from_secs(1)).min(
        deadline
            .checked_sub(Duration::from_secs(2))
            .ok_or_else(|| source("whole-session deadline lacks terminal checkpoint reserve"))?,
    );
    let mut quiesced = false;
    for _ in 0..MAXIMUM_POLLS {
        require_fresh(drain_deadline, "terminal output drain expired")?;
        if matches!(
            driver.poll_quiesce().map_err(show_source)?,
            DiagnosticProgress::Quiesced
        ) {
            quiesced = true;
            break;
        }
        pause_until(drain_deadline).await;
    }
    if !quiesced {
        return Err(source("terminal output drain poll budget exhausted"));
    }

    let body = ironleaf_java::play_disconnect::encode_literal("Private playtest finished")
        .map_err(show_source)?;
    let frame = ironleaf_wire::frame::encode_uncompressed(
        ironleaf_java::play_disconnect::PACKET_ID,
        &body,
        ironleaf_wire::frame::FrameLimits {
            maximum_body_bytes: 511,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show_source)?;
    for _ in 0..MAXIMUM_POLLS {
        require_fresh(drain_deadline, "final disconnect drain expired")?;
        if driver.poll_final_disconnect(&frame).map_err(show_source)? {
            return Ok(());
        }
        pause_until(drain_deadline).await;
    }
    Err(source("final disconnect poll budget exhausted"))
}

fn require_fresh(
    deadline: Instant,
    message: &'static str,
) -> Result<(), ReplacementExecutionError> {
    if Instant::now() >= deadline {
        Err(source(message))
    } else {
        Ok(())
    }
}

async fn pause_until(deadline: Instant) {
    tokio::time::sleep(POLL_PAUSE.min(deadline.saturating_duration_since(Instant::now()))).await;
}

fn source(message: &'static str) -> ReplacementExecutionError {
    ReplacementExecutionError::Source(message.into())
}

fn show_source(error: impl core::fmt::Debug) -> ReplacementExecutionError {
    ReplacementExecutionError::Source(show(error))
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
