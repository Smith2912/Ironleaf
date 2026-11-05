//! Original caller-transport drivers. These facades never authenticate or admit a peer.
//! Callbacks must be nonblocking. Deadline checks use the local monotonic clock;
//! expiry is cooperative, not a timer or process-containment guarantee.
use crate::candidate_bootstrap::{BootstrapError, CandidateBootstrap, MAXIMUM_BOOTSTRAP_BYTES};
use crate::session_authority::{OwnedSliceAuthority, SessionAuthority};
use crate::slice::NetworkRefusal;
use ironleaf_java::{
    configuration_digest::DigestPlanV1,
    configuration_exchange::{ConfigurationExchange, ExchangeError, ExchangePhase},
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
};
use ironleaf_session_policy::{FrameRate, SessionPolicy};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
    primitive::encode_varint,
};
use std::time::{Duration, Instant};

const INPUT: usize = 4101;
const OUTPUT: usize = MAXIMUM_BOOTSTRAP_BYTES + 10;
const MAXIMUM_CONFIGURATION_PLAN_BYTES: usize = 1_048_576;

/// A one-shot, authority-type-bound witness that this host checked a bounded
/// connection was closed immediately before invoking its release hook.
///
/// This witness does not authenticate a peer, identify an authority instance,
/// prove output delivery, or confirm a checkpoint. The constructor is private
/// to this module; the value cannot be cloned or copied. A future override must
/// bind any additional effect to its own resident and attempt, and must not
/// retain or forward the witness.
///
/// ```compile_fail
/// use ironleaf_host::diagnostic_connection::ClosedReleaseProof;
/// let _ = ClosedReleaseProof::<u8> {
///     scope: std::marker::PhantomData,
///     authority: std::marker::PhantomData,
/// };
/// ```
/// ```compile_fail
/// use ironleaf_host::diagnostic_connection::ClosedReleaseProof;
/// fn copy_again(p: ClosedReleaseProof<'_, u8>) { let _ = p.clone(); }
/// ```
/// ```compile_fail
/// use ironleaf_host::diagnostic_connection::ClosedReleaseProof;
/// fn wrong_type<'a>(p: ClosedReleaseProof<'a, u8>) -> ClosedReleaseProof<'a, u16> { p }
/// ```
/// ```compile_fail
/// use ironleaf_host::diagnostic_connection::ClosedReleaseProof;
/// fn stash<'a>(p: ClosedReleaseProof<'a, u8>) -> ClosedReleaseProof<'static, u8> { p }
/// ```
pub struct ClosedReleaseProof<'a, A> {
    scope: std::marker::PhantomData<&'a mut ()>,
    authority: std::marker::PhantomData<fn(A) -> A>,
}

struct ClosedReleaseScope;

impl<'a, A> ClosedReleaseProof<'a, A> {
    fn new(_scope: &'a mut ClosedReleaseScope) -> Self {
        Self {
            scope: std::marker::PhantomData,
            authority: std::marker::PhantomData,
        }
    }
}

/// A separately owned expected configuration transcript. This is a comparison
/// input only: possessing one does not qualify resources or authenticate a peer.
pub struct GuardedConfigurationPlan {
    expected_offer: Vec<u8>,
    expected_data_and_finish: Vec<u8>,
}
impl GuardedConfigurationPlan {
    pub fn new(
        expected_offer: Vec<u8>,
        expected_data_and_finish: Vec<u8>,
    ) -> Result<Self, DiagnosticError> {
        if expected_offer.len() > MAXIMUM_CONFIGURATION_PLAN_BYTES
            || expected_data_and_finish.len() > MAXIMUM_CONFIGURATION_PLAN_BYTES
        {
            return Err(DiagnosticError::ConfigurationPlanUnavailable);
        }
        Ok(Self {
            expected_offer,
            expected_data_and_finish,
        })
    }
}

/// The legacy mode performs no plan comparison and is not an admission proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigurationPlanMode {
    LegacyUnqualified,
    GuardedPending,
    GuardedMatched,
    DigestPending,
    DigestMatched,
}

#[derive(Debug)]
pub enum DiagnosticError {
    ShutdownInProgress,
    ShutdownFrame,
    Quiescing,
    Control(crate::keepalive::ControlError),
    InvalidDeadline,
    InvalidInitialState,
    EarlyInput,
    EarlyControl,
    AllocationCapacity,
    Closed,
    Expired,
    Budget,
    Transport,
    InvalidCount,
    Eof,
    Frame(WireError),
    Configuration(ExchangeError),
    ConfigurationPlanUnavailable,
    ConfigurationPlanMismatch,
    CustomPayload(ironleaf_java::configuration::ConfigurationError),
    CustomChannel,
    ClientInformation(ironleaf_java::configuration::ConfigurationError),
    ClientTickEnd,
    ChatSession(ironleaf_java::play_chat_session::ChatSessionError),
    PlayerInput(ironleaf_java::play_player_input::PlayerInputError),
    PlayControl(ironleaf_java::play_controls::ControlError),
    Bootstrap(BootstrapError),
}
/// Finite refusal location, not a claim about an erased transport fault's cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticBudget {
    Polls,
    Frames,
    Bytes,
    InputBuffer,
    OutputBuffer,
    PlayEnvelopes,
    FrameRate,
    SessionEnvelopeRefused,
}
impl DiagnosticBudget {
    pub fn label(self) -> &'static str {
        match self {
            Self::Polls => "polls",
            Self::Frames => "frames",
            Self::Bytes => "bytes",
            Self::InputBuffer => "input-buffer",
            Self::OutputBuffer => "output-buffer",
            Self::PlayEnvelopes => "play-envelopes",
            Self::FrameRate => "frame-rate",
            Self::SessionEnvelopeRefused => "session-envelope-refused",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboundFrameMetadata {
    pub configuration: bool,
    pub id: i32,
    pub payload_bytes: usize,
}
/// Readonly local counters and numeric framing metadata; no payload or identity.
/// Last frame can precede a later IO/budget failure and is not necessarily its cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundedDiagnostics {
    pub mining_actions: u16,
    pub last_mining_action: Option<crate::gameplay_slice::MiningActionTrace>,
    pub last_movement_refusal: Option<crate::gameplay_slice::MovementRefusal>,
    pub last_inventory_refusal: Option<crate::gameplay_slice::InventoryRefusal>,
    pub last_inventory_refusal_request: Option<crate::gameplay_slice::InventoryRefusalRequest>,
    pub inventory_refusals: u16,
    pub polls: usize,
    pub frames: usize,
    pub bytes: usize,
    pub buffered_input_bytes: usize,
    pub input_bytes_at_close: Option<usize>,
    pub bootstrap_queued: usize,
    pub gameplay_queued: usize,
    pub loaded: bool,
    pub batch_received: bool,
    pub last_frame: Option<InboundFrameMetadata>,
    pub budget: Option<DiagnosticBudget>,
}
impl DiagnosticError {
    /// Closed static vocabulary; never Debug-format nested errors or input data.
    pub fn category(&self) -> &'static str {
        use crate::gameplay_slice::GameplaySliceError;
        use ironleaf_java::gameplay::GameplayError;
        match self {
            Self::ShutdownInProgress => "shutdown-in-progress",
            Self::ShutdownFrame => "shutdown-frame",
            Self::Quiescing => "quiescing",
            Self::Control(crate::keepalive::ControlError::Expired) => "keepalive-expired",
            Self::Control(crate::keepalive::ControlError::Correlation(_)) => {
                "keepalive-correlation"
            }
            Self::Control(crate::keepalive::ControlError::Payload(_)) => "keepalive-payload",
            Self::Control(_) => "keepalive-delivery",
            Self::InvalidDeadline => "invalid-deadline",
            Self::InvalidInitialState => "invalid-initial-state",
            Self::EarlyControl => "early-control-receipt",
            Self::EarlyInput => "early-coalesced-input",
            Self::AllocationCapacity => "allocation-capacity",
            Self::Closed => "closed",
            Self::Expired => "deadline-expired",
            Self::Budget => "budget",
            Self::Transport => "transport-refused",
            Self::InvalidCount => "invalid-io-count",
            Self::Eof => "peer-eof",
            Self::Frame(_) => "frame-rejected",
            Self::Configuration(ExchangeError::UnexpectedPacket) => {
                "configuration-unexpected-packet"
            }
            Self::Configuration(ExchangeError::SelectedPacks) => "configuration-pack-mismatch",
            Self::Configuration(ExchangeError::InboundLimit) => "configuration-inbound-limit",
            Self::Configuration(ExchangeError::Wire(_)) => "configuration-frame",
            Self::Configuration(ExchangeError::Simple(_)) => "configuration-payload",
            Self::Configuration(_) => "configuration-refused",
            Self::ConfigurationPlanUnavailable => "configuration-plan-unavailable",
            Self::ConfigurationPlanMismatch => "configuration-plan-mismatch",
            Self::CustomPayload(_) => "custom-payload-malformed",
            Self::CustomChannel => "custom-channel-refused",
            Self::ClientInformation(_) => "client-information-malformed",
            Self::ClientTickEnd => "tick-end-nonempty",
            Self::ChatSession(_) => "chat-session-malformed",
            Self::PlayerInput(_) => "player-input-malformed",
            Self::PlayControl(ironleaf_java::play_controls::ControlError::OutsideScope) => {
                "play-control-outside-scope"
            }
            Self::PlayControl(_) => "play-control-malformed",
            Self::Bootstrap(BootstrapError::LoadingPending) => "bootstrap-loading-pending",
            Self::Bootstrap(BootstrapError::OutputPending) => "bootstrap-output-pending",
            Self::Bootstrap(BootstrapError::ControlPayload) => "bootstrap-control-malformed",
            Self::Bootstrap(BootstrapError::DuplicateControl) => "bootstrap-control-duplicate",
            Self::Bootstrap(BootstrapError::Gameplay(GameplaySliceError::Gameplay(
                GameplayError::UnknownPacketId(_),
            ))) => "play-unsupported-packet",
            Self::Bootstrap(BootstrapError::Gameplay(GameplaySliceError::Sequence(
                ironleaf_integration::action_sequence::SequenceError::StaleSequence,
            ))) => "play-sequence-stale",
            Self::Bootstrap(BootstrapError::Gameplay(GameplaySliceError::Sequence(
                ironleaf_integration::action_sequence::SequenceError::NegativeSequence,
            ))) => "play-sequence-negative",
            Self::Bootstrap(BootstrapError::Gameplay(GameplaySliceError::Sequence(_))) => {
                "play-sequence-refused"
            }
            Self::Bootstrap(BootstrapError::Gameplay(GameplaySliceError::PendingPosition)) => {
                "play-position-ack-pending"
            }
            Self::Bootstrap(BootstrapError::Gameplay(GameplaySliceError::Gameplay(_))) => {
                "play-payload-malformed"
            }
            Self::Bootstrap(BootstrapError::Gameplay(GameplaySliceError::InventoryRequest(_))) => {
                "inventory-request-malformed"
            }
            Self::Bootstrap(BootstrapError::Gameplay(_)) => "play-input-refused",
            Self::Bootstrap(_) => "bootstrap-refused",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticProgress {
    Quiesced,
    Pending,
    Output,
    Input,
    Closed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundedObservation {
    pub configuration_phase: ExchangePhase,
    pub play_started: bool,
    pub ready_for_actions: bool,
    pub actions: usize,
    pub keepalives_issued: u8,
    pub keepalives_accepted: u8,
    pub pending_output_bytes: usize,
    pub quiescing: bool,
    pub quiesce_drained: bool,
    pub closed: bool,
}

/// Owning a caller transport establishes only diagnostic association. No socket,
/// HTTP receipt, identity, cipher, same-peer or network-admission proof is produced.
pub struct DiagnosticConnection<T: CandidateTransport, A: SessionAuthority = OwnedSliceAuthority> {
    policy: SessionPolicy,
    rate: Option<FrameRate>,
    play_work_deadline: Instant,
    pre_probe_input_bytes: usize,
    quiescing: bool,
    quiesce_drained: bool,
    control: crate::keepalive::KeepAlive,
    clock_origin: Instant,
    #[cfg(test)]
    clock_override: Option<u64>,
    transport: Option<T>,
    configuration: ConfigurationExchange,
    configuration_plan: Option<GuardedConfigurationPlan>,
    digest_plan: Option<DigestPlanV1>,
    configuration_plan_mode: ConfigurationPlanMode,
    bootstrap: CandidateBootstrap<A>,
    input: Vec<u8>,
    output: Vec<u8>,
    offset: usize,
    deadline: Instant,
    polls: usize,
    frames: usize,
    bytes: usize,
    hooks: Option<SessionHooks<T>>,
    play_started: bool,
    initial_player_input: Option<u8>,
    actions: usize,
    last_frame: Option<InboundFrameMetadata>,
    budget: Option<DiagnosticBudget>,
    input_bytes_at_close: Option<usize>,
}
struct SessionHooks<T> {
    begin_play: fn(&mut T) -> Result<(), TransportFault>,
    before_action: fn(&mut T) -> Result<(), TransportFault>,
}
/// Finite driver facade. A generic implementation supplies policy hooks, not
/// admission authority. The actual sealed session owns its deadline and ledger;
/// this facade cannot renew either and exposes no mutable transport.
#[allow(
    clippy::large_enum_variant,
    reason = "recover complete owner inline without allocation on failure"
)]
pub enum TerminalSessionFailure<T: BoundedTransport> {
    Open(BoundedConnection<T>),
    Model(ironleaf_integration::fractional_survival::FractionalRetirementFailure),
}
impl<T: BoundedTransport> std::fmt::Debug for TerminalSessionFailure<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TerminalSessionFailure { complete_custody: retained }")
    }
}
pub struct BoundedConnection<T: BoundedTransport, A: SessionAuthority = OwnedSliceAuthority> {
    inner: DiagnosticConnection<T, A>,
    shutdown: Vec<u8>,
    shutdown_offset: usize,
    shutdown_done: bool,
}
impl<T: BoundedTransport, A: SessionAuthority> BoundedConnection<T, A> {
    pub fn diagnostics(&self) -> BoundedDiagnostics {
        BoundedDiagnostics {
            mining_actions: self.inner.bootstrap.gameplay().mining_actions(),
            last_mining_action: self.inner.bootstrap.gameplay().last_mining_action(),
            last_movement_refusal: self.inner.bootstrap.gameplay().last_movement_refusal(),
            last_inventory_refusal: self.inner.bootstrap.gameplay().last_inventory_refusal(),
            last_inventory_refusal_request: self
                .inner
                .bootstrap
                .gameplay()
                .last_inventory_refusal_request(),
            inventory_refusals: self.inner.bootstrap.gameplay().inventory_refusals(),
            polls: self.inner.polls,
            frames: self.inner.frames,
            bytes: self.inner.bytes,
            buffered_input_bytes: self.inner.input.len(),
            input_bytes_at_close: self.inner.input_bytes_at_close,
            bootstrap_queued: self.inner.bootstrap.queued_bootstrap(),
            gameplay_queued: self.inner.bootstrap.gameplay().queued_outputs(),
            loaded: self.inner.bootstrap.loaded(),
            batch_received: self.inner.bootstrap.batch_received(),
            last_frame: self.inner.last_frame,
            budget: self.inner.budget,
        }
    }
    /// Readonly production-driver evidence. It exposes no transport mutation,
    /// peer receipt, checkpoint claim, or deadline renewal.
    pub fn observation(&self) -> BoundedObservation {
        let configuration = self
            .inner
            .configuration
            .peek_output()
            .map_or(0, <[u8]>::len);
        let control = self.inner.control.output().map_or(0, <[u8]>::len);
        BoundedObservation {
            configuration_phase: self.inner.configuration.phase(),
            play_started: self.inner.play_started,
            ready_for_actions: self.inner.bootstrap.ready_for_actions(),
            actions: self.inner.actions,
            keepalives_issued: self.inner.control.issued(),
            keepalives_accepted: self.inner.control.accepted(),
            pending_output_bytes: configuration
                .saturating_add(self.inner.output.len().saturating_sub(self.inner.offset))
                .saturating_add(control),
            quiescing: self.inner.quiescing,
            quiesce_drained: self.inner.quiesce_drained,
            closed: self.inner.is_closed(),
        }
    }
    /// Readonly access for exact transport-owned nonce and cumulative native
    /// usage assertions. No socket/cipher operation is exposed here.
    pub fn work_deadline(&self) -> Instant {
        self.inner.active_deadline()
    }
    pub fn transport(&self) -> Option<&T> {
        self.inner.transport.as_ref()
    }
    /// Caller must supply a separately reviewed Play final-frame contract. This
    /// validates byte custody/framing only, never meaning, peer receipt or save.
    /// Requires prior output-only quiescence and actual Play phase. At most512
    /// bytes/one native final segment; no reads, ticks or renewed deadline.
    pub fn poll_shutdown_frame(&mut self, frame: &[u8]) -> Result<bool, DiagnosticError> {
        let result = (|| {
            if Instant::now() >= self.inner.deadline {
                return Err(DiagnosticError::Expired);
            }
            if self.shutdown_done {
                return if self.shutdown == frame {
                    Ok(true)
                } else {
                    Err(DiagnosticError::ShutdownFrame)
                };
            }
            if !self.inner.quiescing
                || !self.inner.quiesce_drained
                || !self.inner.play_started
                || self.inner.is_closed()
                || self.inner.configuration.peek_output().is_some()
                || !self.inner.output.is_empty()
                || self.inner.control.output().is_some()
            {
                return Err(DiagnosticError::ShutdownFrame);
            }
            if self.inner.polls >= self.inner.policy.polls()
                || self.inner.bytes >= self.inner.policy.io_bytes()
            {
                self.inner.budget = Some(if self.inner.polls >= self.inner.policy.polls() {
                    DiagnosticBudget::Polls
                } else {
                    DiagnosticBudget::Bytes
                });
                return Err(DiagnosticError::Budget);
            }
            self.inner.polls += 1;
            if self.shutdown.is_empty() {
                if frame.len()
                    > self
                        .inner
                        .policy
                        .io_bytes()
                        .saturating_sub(self.inner.bytes)
                {
                    self.inner.budget = Some(DiagnosticBudget::Bytes);
                    return Err(DiagnosticError::Budget);
                }
                if frame.is_empty() || frame.len() > 512 {
                    return Err(DiagnosticError::ShutdownFrame);
                }
                let parsed = decode_uncompressed(
                    frame,
                    FrameLimits {
                        maximum_body_bytes: 511,
                        maximum_length_prefix_bytes: 5,
                    },
                )
                .map_err(DiagnosticError::Frame)?
                .ok_or(DiagnosticError::ShutdownFrame)?;
                if parsed.consumed != frame.len() {
                    return Err(DiagnosticError::ShutdownFrame);
                }
                self.shutdown
                    .try_reserve_exact(frame.len())
                    .map_err(|_| DiagnosticError::AllocationCapacity)?;
                self.shutdown.extend_from_slice(frame);
                self.inner
                    .transport
                    .as_mut()
                    .ok_or(DiagnosticError::Closed)?
                    .stage_shutdown(frame)
                    .map_err(|_| DiagnosticError::Transport)?;
            } else if self.shutdown != frame {
                return Err(DiagnosticError::ShutdownFrame);
            }
            let source = &self.shutdown[self.shutdown_offset..];
            match self
                .inner
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?
                .write_shutdown(source)
                .map_err(|_| DiagnosticError::Transport)?
            {
                WriteResult::Pending => Ok(false),
                WriteResult::Bytes(n) => {
                    if n == 0
                        || n > source.len()
                        || n > self
                            .inner
                            .policy
                            .io_bytes()
                            .saturating_sub(self.inner.bytes)
                    {
                        return Err(DiagnosticError::InvalidCount);
                    }
                    self.inner.bytes += n;
                    self.shutdown_offset += n;
                    if Instant::now() >= self.inner.deadline {
                        return Err(DiagnosticError::Expired);
                    }
                    if self.shutdown_offset == self.shutdown.len() {
                        self.shutdown_done = true;
                        self.inner.close();
                        Ok(true)
                    } else {
                        Ok(false)
                    }
                }
            }
        })();
        if result.is_err() {
            self.inner.close();
        }
        result
    }
    /// Output-only terminal transition. Quiesced is not a protocol-close receipt.
    pub fn poll_quiesce(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        if !self.shutdown.is_empty() && !self.shutdown_done {
            return Err(DiagnosticError::ShutdownInProgress);
        }
        self.inner.quiescing = true;
        self.inner.poll()
    }
    /// Consume a closed borrowed connection, releasing the resident borrow.
    /// An open driver is returned intact and retains all transport/model custody.
    #[allow(clippy::result_large_err)]
    pub fn release_closed(mut self) -> Result<(), (Self, Option<BootstrapError>)> {
        if !self.is_closed() {
            return Err((self, None));
        }
        let mut scope = ClosedReleaseScope;
        let proof = ClosedReleaseProof::<A>::new(&mut scope);
        if let Err(error) = self.inner.bootstrap.end_on_closed_release(proof) {
            return Err((self, Some(error)));
        }
        Ok(())
    }
    /// Deadline must be the whole-session deadline declared before authentication.
    /// This cooperative check never substitutes for the owned worker watchdog.
    pub fn new_bounded(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
    ) -> Result<Self, DiagnosticError> {
        Self::new_bounded_with_retained_input(transport, configuration, bootstrap, deadline, &[])
    }
    /// Transfer already decrypted bytes from the Login boundary into this
    /// connection's original bounded input custody. They are charged once and
    /// classified before any newly scheduled Configuration output can advance
    /// the receive phase. This transfers bytes only, never admission authority.
    pub fn new_bounded_with_retained_input(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
        retained_input: &[u8],
    ) -> Result<Self, DiagnosticError> {
        Self::new_bounded_inner(
            transport,
            configuration,
            bootstrap,
            deadline,
            retained_input,
            None,
        )
    }
    /// Guarded comparison is scoped to this connection and does not qualify the
    /// supplied plan or activate native admission. Missing plans are refused.
    pub fn new_bounded_guarded(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
        retained_input: &[u8],
        plan: Option<GuardedConfigurationPlan>,
    ) -> Result<Self, DiagnosticError> {
        let plan = plan.ok_or(DiagnosticError::ConfigurationPlanUnavailable)?;
        Self::new_bounded_inner(
            transport,
            configuration,
            bootstrap,
            deadline,
            retained_input,
            Some(plan),
        )
    }
    /// Versioned digest guard; compare preamble and offer before the transport
    /// can stage them. A matching caller-supplied plan is not admission proof.
    pub fn new_bounded_digest_guarded(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
        retained_input: &[u8],
        plan: Option<DigestPlanV1>,
    ) -> Result<Self, DiagnosticError> {
        let plan = plan.ok_or(DiagnosticError::ConfigurationPlanUnavailable)?;
        if !configuration
            .compare_digest_pre_offer(&plan)
            .map_err(DiagnosticError::Configuration)?
        {
            return Err(DiagnosticError::ConfigurationPlanMismatch);
        }
        let mut result = Self::new_bounded_inner(
            transport,
            configuration,
            bootstrap,
            deadline,
            retained_input,
            None,
        )?;
        result.inner.digest_plan = Some(plan);
        result.inner.configuration_plan_mode = ConfigurationPlanMode::DigestPending;
        Ok(result)
    }
    fn new_bounded_inner(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
        retained_input: &[u8],
        plan: Option<GuardedConfigurationPlan>,
    ) -> Result<Self, DiagnosticError> {
        if retained_input.len() > INPUT || retained_input.len() > bootstrap.policy().io_bytes() {
            return Err(DiagnosticError::Budget);
        }
        let maximum_duration = Duration::from_secs(bootstrap.policy().whole_seconds());
        let mut inner = DiagnosticConnection::new_inner(
            transport,
            configuration,
            bootstrap,
            deadline,
            maximum_duration,
            Some(SessionHooks {
                begin_play: T::begin_play,
                before_action: T::before_action,
            }),
            plan,
        )?;
        inner.input.extend_from_slice(retained_input);
        inner.bytes = retained_input.len();
        Ok(Self {
            shutdown: Vec::new(),
            shutdown_offset: 0,
            shutdown_done: false,
            inner,
        })
    }
    pub fn bootstrap(&self) -> &CandidateBootstrap<A> {
        self.inner.bootstrap()
    }
    /// Exact deployed session-loop gate, shared with framed cadence tests.
    /// This extraction intentionally does not yet include retained transport
    /// output; the existing tick operation still refuses that output itself.
    pub fn scheduling_ready(&self) -> bool {
        self.bootstrap().ready_for_actions()
            && self.bootstrap().queued_bootstrap() == 0
            && self.bootstrap().gameplay().queued_outputs() == 0
    }
    pub fn configuration_phase(&self) -> ExchangePhase {
        self.inner.configuration_phase()
    }
    pub fn configuration_plan_mode(&self) -> ConfigurationPlanMode {
        self.inner.configuration_plan_mode()
    }
    pub fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
    pub fn close(&mut self) {
        self.inner.close();
    }
    pub fn poll(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        if !self.shutdown.is_empty() && !self.shutdown_done {
            return Err(DiagnosticError::ShutdownInProgress);
        }
        self.inner.poll()
    }
    pub fn tick(&mut self) -> Result<bool, DiagnosticError> {
        if !self.shutdown.is_empty() && !self.shutdown_done {
            return Err(DiagnosticError::ShutdownInProgress);
        }
        self.inner.tick()
    }
}
impl<T: BoundedTransport> BoundedConnection<T> {
    /// Consumes only a closed connection; refusal returns complete live custody.
    #[allow(clippy::result_large_err)]
    pub fn close_into_session_parts(
        mut self,
    ) -> Result<
        ironleaf_integration::fractional_survival::FractionalSessionParts,
        ironleaf_integration::fractional_survival::FractionalRetirementFailure,
    > {
        self.close();
        self.inner.bootstrap.into_session_parts()
    }
    /// Refuses an open connection without consuming any of its custody.
    #[allow(clippy::result_large_err)]
    pub fn into_session_parts(
        self,
    ) -> Result<
        ironleaf_integration::fractional_survival::FractionalSessionParts,
        TerminalSessionFailure<T>,
    > {
        if !self.is_closed() {
            return Err(TerminalSessionFailure::Open(self));
        }
        self.inner
            .bootstrap
            .into_session_parts()
            .map_err(TerminalSessionFailure::Model)
    }
    /// Legacy world-only transfer deliberately discards player state.
    #[allow(clippy::result_large_err)]
    pub fn into_world_editor(
        mut self,
    ) -> Result<ironleaf_integration::edit_owner::ChunkEditor, Self> {
        if !self.is_closed() {
            return Err(self);
        }
        match self.inner.bootstrap.into_world_editor() {
            Ok(editor) => Ok(editor),
            Err(bootstrap) => {
                self.inner.bootstrap = bootstrap;
                Err(self)
            }
        }
    }
}
impl<T: CandidateTransport, A: SessionAuthority> DiagnosticConnection<T, A> {
    /// Absolute local monotonic deadline, at most ten seconds from construction.
    pub fn new_diagnostic(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
    ) -> Result<Self, DiagnosticError> {
        Self::new_inner(
            transport,
            configuration,
            bootstrap,
            deadline,
            Duration::from_secs(10),
            None,
            None,
        )
    }
    fn new_inner(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
        maximum_duration: Duration,
        hooks: Option<SessionHooks<T>>,
        configuration_plan: Option<GuardedConfigurationPlan>,
    ) -> Result<Self, DiagnosticError> {
        let now = Instant::now();
        let policy = bootstrap.policy();
        if deadline <= now || deadline.duration_since(now) > maximum_duration {
            return Err(DiagnosticError::InvalidDeadline);
        }
        if !configuration.is_initial_output_boundary()
            || bootstrap.queued_bootstrap() != bootstrap.initial_packet_count()
            || bootstrap.loaded()
            || bootstrap.batch_received()
        {
            return Err(DiagnosticError::InvalidInitialState);
        }
        let mut input = Vec::new();
        input
            .try_reserve_exact(INPUT)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(OUTPUT)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        let configuration_plan_mode = if configuration_plan.is_some() {
            ConfigurationPlanMode::GuardedPending
        } else {
            ConfigurationPlanMode::LegacyUnqualified
        };
        Ok(Self {
            policy,
            rate: None,
            pre_probe_input_bytes: 0,
            play_work_deadline: if policy.play_seconds().is_some() {
                deadline - Duration::from_secs(policy.terminal_seconds())
            } else {
                deadline
            },
            transport: Some(transport),
            quiescing: false,
            quiesce_drained: false,
            control: crate::keepalive::KeepAlive::with_policy(policy)
                .map_err(DiagnosticError::Control)?,
            clock_origin: now,
            #[cfg(test)]
            clock_override: None,
            configuration,
            configuration_plan,
            digest_plan: None,
            configuration_plan_mode,
            bootstrap,
            input,
            output,
            offset: 0,
            deadline,
            polls: 0,
            frames: 0,
            bytes: 0,
            hooks,
            play_started: false,
            initial_player_input: None,
            actions: 0,
            last_frame: None,
            budget: None,
            input_bytes_at_close: None,
        })
    }
    pub fn network_input(&self, _bytes: &[u8]) -> Result<(), NetworkRefusal> {
        Err(NetworkRefusal::AuthenticationUnavailable)
    }
    pub fn bootstrap(&self) -> &CandidateBootstrap<A> {
        &self.bootstrap
    }
    pub fn configuration_phase(&self) -> ExchangePhase {
        self.configuration.phase()
    }
    pub fn configuration_plan_mode(&self) -> ConfigurationPlanMode {
        self.configuration_plan_mode
    }
    pub fn is_closed(&self) -> bool {
        self.transport.is_none()
    }
    pub fn close(&mut self) {
        if self.transport.is_some() {
            self.input_bytes_at_close = Some(self.input.len());
        }
        self.control.close(self.control_now());
        self.transport.take();
        self.input.clear();
        self.output.clear();
        self.offset = 0;
    }
    fn control_now(&self) -> u64 {
        #[cfg(test)]
        if let Some(now) = self.clock_override {
            return now;
        }
        u64::try_from(self.clock_origin.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
    fn stage_output(&mut self) -> Result<(), DiagnosticError> {
        if self.configuration.phase() != ExchangePhase::CandidateComplete
            || !self.output.is_empty()
            || self.control.output().is_some()
        {
            return Ok(());
        }
        // Finish the physics portion of an ALREADY reserved server interval
        // after its complete resource/health output has drained, before reading
        // or dispatching any later peer action. This mints no scheduler credit.
        // Correction ACK remains gated by the original pending-teleport path.
        if self.bootstrap.gameplay().tick_pending()
            && self.bootstrap.gameplay().pending_teleport().is_none()
            && self.bootstrap.queued_bootstrap() == 0
            && self.bootstrap.gameplay().queued_outputs() == 0
        {
            self.bootstrap
                .continue_tick()
                .map_err(DiagnosticError::Bootstrap)?;
        }
        if let Some(packet) = self.bootstrap.pop_output() {
            let (id, id_len) = encode_varint(packet.id());
            let body = packet
                .as_bytes()
                .len()
                .checked_add(id_len)
                .ok_or(DiagnosticError::Budget)?;
            let signed = i32::try_from(body).map_err(|_| DiagnosticError::Budget)?;
            let (prefix, prefix_len) = encode_varint(signed);
            if body + prefix_len > OUTPUT {
                self.budget = Some(DiagnosticBudget::OutputBuffer);
                return Err(DiagnosticError::Budget);
            }
            self.output.extend_from_slice(&prefix[..prefix_len]);
            self.output.extend_from_slice(&id[..id_len]);
            self.output.extend_from_slice(packet.as_bytes());
        }
        Ok(())
    }
    /// At most one write, one read and one frame per call. Retained configuration
    /// input is classified before output drain can advance its receive phase.
    /// Only the transport's validated returned count advances private output.
    pub fn poll(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        let result = self.poll_inner();
        if result.is_err() {
            self.close();
        }
        result
    }
    fn active_deadline(&self) -> Instant {
        if self.quiescing {
            self.deadline
        } else if self.policy.play_seconds().is_some() && !self.play_started {
            (self.deadline - Duration::from_secs(self.policy.whole_seconds() - 15))
                .min(self.play_work_deadline)
        } else {
            self.play_work_deadline
        }
    }
    fn poll_inner(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        if self.is_closed() {
            return Err(DiagnosticError::Closed);
        }
        if Instant::now() >= self.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        if self.polls >= self.policy.polls()
            || self.frames >= self.policy.frames()
            || self.bytes >= self.policy.io_bytes()
        {
            self.budget = Some(if self.polls >= self.policy.polls() {
                DiagnosticBudget::Polls
            } else if self.frames >= self.policy.frames() {
                DiagnosticBudget::Frames
            } else {
                DiagnosticBudget::Bytes
            });
            return Err(DiagnosticError::Budget);
        }
        self.polls += 1;
        if !self.quiescing {
            let issued_before = self.control.issued();
            self.control
                .poll(
                    self.control_now(),
                    u64::try_from(
                        self.deadline
                            .saturating_duration_since(Instant::now())
                            .as_nanos(),
                    )
                    .unwrap_or(u64::MAX),
                    self.play_started
                        && self.bootstrap.ready_for_actions()
                        && self.bootstrap.queued_bootstrap() == 0
                        && self.bootstrap.gameplay().queued_outputs() == 0
                        && self.output.is_empty()
                        && (self.input.is_empty() || self.policy.play_seconds().is_some()),
                )
                .map_err(DiagnosticError::Control)?;
            if self.control.issued() != issued_before {
                self.pre_probe_input_bytes = self.input.len();
            }
        }
        let retained_configuration = !self.quiescing
            && self.configuration.phase() != ExchangePhase::CandidateComplete
            && !self.input.is_empty();
        if retained_configuration && self.dispatch()? {
            return Ok(DiagnosticProgress::Input);
        }
        if self.configuration.phase() == ExchangePhase::SendingDataAndFinish
            && self.configuration_plan_mode == ConfigurationPlanMode::GuardedPending
        {
            let plan = self
                .configuration_plan
                .as_ref()
                .ok_or(DiagnosticError::ConfigurationPlanUnavailable)?;
            let matches = self
                .configuration
                .compare_planned_output(&plan.expected_offer, &plan.expected_data_and_finish)
                .map_err(DiagnosticError::Configuration)?;
            if !matches {
                return Err(DiagnosticError::ConfigurationPlanMismatch);
            }
            self.configuration_plan.take();
            self.configuration_plan_mode = ConfigurationPlanMode::GuardedMatched;
        }
        if self.configuration.phase() == ExchangePhase::SendingDataAndFinish
            && self.configuration_plan_mode == ConfigurationPlanMode::DigestPending
        {
            let plan = self
                .digest_plan
                .as_ref()
                .ok_or(DiagnosticError::ConfigurationPlanUnavailable)?;
            if !self
                .configuration
                .compare_digest_sequence(plan)
                .map_err(DiagnosticError::Configuration)?
            {
                return Err(DiagnosticError::ConfigurationPlanMismatch);
            }
            self.digest_plan.take();
            self.configuration_plan_mode = ConfigurationPlanMode::DigestMatched;
        }
        self.stage_output()?;
        // A fragmented retained configuration frame must complete in its
        // original phase. Holding output here prevents an early progress ACK
        // from becoming valid merely because its last bytes arrived later.
        let mut writing_control = false;
        let source = if retained_configuration {
            None
        } else if let Some(bytes) = self.configuration.peek_output() {
            Some(bytes)
        } else if !self.output.is_empty() {
            Some(&self.output[self.offset..])
        } else {
            writing_control = true;
            self.control.output()
        };
        if let Some(source) = source {
            self.quiesce_drained = false;
            let source = &source[..source
                .len()
                .min(4096)
                .min(self.policy.io_bytes() - self.bytes)];
            let length = source.len();
            let written = self
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?
                .write(source)
                .map_err(|_| DiagnosticError::Transport)?;
            if Instant::now() >= self.active_deadline() {
                return Err(DiagnosticError::Expired);
            }
            match written {
                WriteResult::Pending => return Ok(DiagnosticProgress::Pending),
                WriteResult::Bytes(n) => {
                    if Instant::now() >= self.active_deadline() {
                        return Err(DiagnosticError::Expired);
                    }
                    if n == 0 || n > length {
                        return Err(DiagnosticError::InvalidCount);
                    }
                    self.bytes += n;
                    if self.configuration.peek_output().is_some() {
                        self.configuration
                            .consume_written(n)
                            .map_err(DiagnosticError::Configuration)?;
                    } else if writing_control {
                        self.control
                            .written(n, self.control_now())
                            .map_err(DiagnosticError::Control)?;
                    } else {
                        self.offset += n;
                        if self.offset == self.output.len() {
                            self.output.clear();
                            self.offset = 0;
                        }
                    }
                    return Ok(DiagnosticProgress::Output);
                }
            }
        }
        if self.quiescing {
            self.quiesce_drained = true;
            return Ok(DiagnosticProgress::Quiesced);
        }
        if self.dispatch()? {
            return Ok(DiagnosticProgress::Input);
        }
        let mut read = [0_u8; 4096];
        let room = (INPUT - self.input.len())
            .min(read.len())
            .min(self.policy.io_bytes() - self.bytes);
        if room == 0 {
            self.budget = Some(if self.bytes >= self.policy.io_bytes() {
                DiagnosticBudget::Bytes
            } else {
                DiagnosticBudget::InputBuffer
            });
            return Err(DiagnosticError::Budget);
        }
        let received = self
            .transport
            .as_mut()
            .ok_or(DiagnosticError::Closed)?
            .read(&mut read[..room])
            .map_err(|_| DiagnosticError::Transport)?;
        if Instant::now() >= self.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        match received {
            ReadResult::Pending => Ok(DiagnosticProgress::Pending),
            ReadResult::Eof => Err(DiagnosticError::Eof),
            ReadResult::Bytes(n) => {
                if Instant::now() >= self.active_deadline() {
                    return Err(DiagnosticError::Expired);
                }
                if n == 0 || n > room {
                    return Err(DiagnosticError::InvalidCount);
                }
                self.bytes += n;
                self.input.extend_from_slice(&read[..n]);
                if self.dispatch()? {
                    Ok(DiagnosticProgress::Input)
                } else {
                    Ok(DiagnosticProgress::Pending)
                }
            }
        }
    }
    fn dispatch(&mut self) -> Result<bool, DiagnosticError> {
        let consumed = if self.configuration.phase() != ExchangePhase::CandidateComplete {
            if let Ok(Some(frame)) = decode_uncompressed(
                &self.input,
                FrameLimits {
                    maximum_body_bytes: 4096,
                    maximum_length_prefix_bytes: 5,
                },
            ) {
                self.last_frame = Some(InboundFrameMetadata {
                    configuration: true,
                    id: frame.id,
                    payload_bytes: frame.payload.len(),
                });
            }
            self.configuration
                .receive(&self.input)
                .map_err(DiagnosticError::Configuration)?
                .map(|step| step.consumed)
        } else {
            if self.bootstrap.ready_for_actions()
                && self.bootstrap.queued_bootstrap() == 0
                && self.bootstrap.gameplay().queued_outputs() == 0
            {
                self.enter_play()?;
            }
            let Some(packet) = decode_uncompressed(
                &self.input,
                FrameLimits {
                    maximum_body_bytes: 4096,
                    maximum_length_prefix_bytes: 5,
                },
            )
            .map_err(DiagnosticError::Frame)?
            else {
                return Ok(false);
            };
            self.last_frame = Some(InboundFrameMetadata {
                configuration: false,
                id: packet.id,
                payload_bytes: packet.payload.len(),
            });
            if self.play_started {
                if let Some(hooks) = &self.hooks {
                    if self.actions >= self.policy.envelopes() {
                        self.budget = Some(DiagnosticBudget::PlayEnvelopes);
                        return Err(DiagnosticError::Budget);
                    }
                    if self.policy.play_seconds().is_some()
                        && self.policy.io_bytes() - self.bytes < 4096
                    {
                        self.budget = Some(DiagnosticBudget::Bytes);
                        return Err(DiagnosticError::Budget);
                    }
                    let now = self.control_now();
                    if self.rate.as_mut().is_some_and(|rate| !rate.admit(now)) {
                        self.budget = Some(DiagnosticBudget::FrameRate);
                        return Err(DiagnosticError::Budget);
                    }
                    self.actions += 1;
                    (hooks.before_action)(self.transport.as_mut().ok_or(DiagnosticError::Closed)?)
                        .map_err(|_| {
                            self.budget = Some(DiagnosticBudget::SessionEnvelopeRefused);
                            DiagnosticError::Budget
                        })?;
                    if Instant::now() >= self.active_deadline() {
                        return Err(DiagnosticError::Expired);
                    }
                }
            }
            if packet.id == ironleaf_java::play_chat_session::PACKET_ID {
                // A client may send this before loading controls. Validate its
                // exact bounded wire layout, then discard untrusted fields;
                // secure chat is unsupported. No identity/key/loading grant.
                // Existing frames/IO and post-ready envelope charges still apply.
                ironleaf_java::play_chat_session::discard_notification(packet.payload)
                    .map_err(DiagnosticError::ChatSession)?;
            } else if packet.id == ironleaf_java::play_player_input::PACKET_ID {
                // Advisory key flags grant no movement, jump, sprint or loading
                // authority. Preserve the normal frame/envelope charges above.
                let input = ironleaf_java::play_player_input::decode(packet.payload)
                    .map_err(DiagnosticError::PlayerInput)?;
                if self.play_started {
                    self.bootstrap
                        .trusted_ground_input(input.flags)
                        .map_err(DiagnosticError::Bootstrap)?;
                } else {
                    // Retain one latest advisory state until all original
                    // loading/output/position-ACK gates admit Play. No tick,
                    // physics, loading progress or identity follows from it.
                    self.initial_player_input = Some(input.flags);
                }
            } else if matches!(packet.id, 0x28 | 0x2a | 0x2e | 0x2f) {
                // Finite, version-pinned notifications only. The server's Join
                // identity binds commands; validation grants no state/physics.
                // Stateful use/inventory requests stay in the gameplay bridge.
                let control = ironleaf_java::play_controls::decode(
                    packet.id,
                    packet.payload,
                    self.bootstrap.player_entity_id(),
                )
                .map_err(DiagnosticError::PlayControl)?;
                if let ironleaf_java::play_controls::AdvisoryControl::Sprint { active } = control {
                    if self.play_started {
                        self.bootstrap
                            .trusted_sprint(active)
                            .map_err(DiagnosticError::Bootstrap)?;
                    } else if self.bootstrap.loaded() {
                        // The client is loaded, but initial admission still
                        // owns physical state. Merge only ordered intent into the
                        // same bounded advisory slot used by PlayerInput. A later
                        // full input replaces it; a later sprint changes one bit.
                        let controls = self.bootstrap.gameplay().ground_controls();
                        let current = (u8::from(controls.jump_requested) << 4)
                            | (u8::from(controls.crouching) << 5)
                            | (u8::from(controls.sprinting) << 6);
                        let flags = self.initial_player_input.get_or_insert(current);
                        *flags = (*flags & !64) | if active { 64 } else { 0 };
                    }
                }
            } else if packet.id == 0x0d {
                // End of the client's tick is an empty notification, never an
                // instruction to tick our model, grant credit or finish loading.
                if !packet.payload.is_empty() {
                    return Err(DiagnosticError::ClientTickEnd);
                }
            } else if packet.id == ironleaf_java::play_settings::PACKET_ID {
                // Validate the shared26.3 body including particles. This first
                // slice keeps fixed radius/model policy; client preferences do
                // not change admission, loading or authoritative gameplay.
                ironleaf_java::play_settings::decode(packet.payload)
                    .map_err(DiagnosticError::ClientInformation)?;
            } else if packet.id == 0x16 {
                // Protocol777 Play CustomPayload shares the existing bounded
                // Configuration payload layout, but carries no phase progress.
                // Discard the borrowed extension without invoking gameplay or
                // granting channel semantics. The outer frame/envelope charges
                // above still apply, including after loading has completed.
                let ironleaf_java::configuration::ServerboundConfiguration::CustomPayload {
                    identifier,
                    ..
                } = ironleaf_java::configuration::decode_serverbound(
                    2,
                    packet.payload,
                    ironleaf_java::configuration::ConfigurationLimits {
                        maximum_payload_bytes: 4095,
                        maximum_rest_bytes: 4095,
                        maximum_cookie_bytes: 0,
                        maximum_list_entries: 0,
                    },
                )
                .map_err(DiagnosticError::CustomPayload)?
                else {
                    return Err(DiagnosticError::CustomChannel);
                };
                if !custom_channel(identifier) {
                    return Err(DiagnosticError::CustomChannel);
                }
            } else if packet.id == 0x1c {
                if self.pre_probe_input_bytes != 0 {
                    return Err(DiagnosticError::EarlyControl);
                }
                self.control
                    .accept(packet.payload, self.control_now())
                    .map_err(DiagnosticError::Control)?;
            } else {
                if self.play_started
                    && !self.bootstrap.ready_for_actions()
                    && packet.id == self.bootstrap.close_packet_id()
                {
                    self.bootstrap.trusted_correction_close(packet.payload)
                } else if self.play_started
                    && !self.bootstrap.ready_for_actions()
                    && packet.id == 0x29
                {
                    self.bootstrap.trusted_correction_control(packet.payload)
                } else {
                    self.bootstrap.trusted_payload(packet.id, packet.payload)
                }
                .map_err(DiagnosticError::Bootstrap)?;
            }
            Some(packet.consumed)
        };
        if let Some(n) = consumed {
            // Active configuration tails are classified before any subsequent
            // drain, allowing optional frames without legalizing early receipts.
            // The transition to bootstrap retains its strict phase boundary.
            if self.input.len() > n
                && self.configuration.phase() == ExchangePhase::CandidateComplete
                && self.bootstrap.queued_bootstrap() != 0
            {
                return Err(DiagnosticError::EarlyInput);
            }
            self.pre_probe_input_bytes = self.pre_probe_input_bytes.saturating_sub(n);
            self.input.drain(..n);
            self.frames += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn enter_play(&mut self) -> Result<(), DiagnosticError> {
        if !self.play_started {
            if let Some(hooks) = &self.hooks {
                (hooks.begin_play)(self.transport.as_mut().ok_or(DiagnosticError::Closed)?)
                    .map_err(|_| DiagnosticError::Transport)?;
                if Instant::now() >= self.active_deadline() {
                    return Err(DiagnosticError::Expired);
                }
            }
            if let Some(play_seconds) = self.policy.play_seconds() {
                if Instant::now() >= self.active_deadline() {
                    return Err(DiagnosticError::Expired);
                }
                self.play_work_deadline = self
                    .play_work_deadline
                    .min(Instant::now() + Duration::from_secs(play_seconds));
                self.rate = Some(FrameRate::new(self.control_now()));
            }
            if let Some(flags) = self.initial_player_input.take() {
                self.bootstrap
                    .trusted_ground_input(flags)
                    .map_err(DiagnosticError::Bootstrap)?;
            }
            self.play_started = true;
            self.control.begin(self.control_now());
        }
        Ok(())
    }
    /// Explicit original tick after all retained connection output has drained.
    pub fn tick(&mut self) -> Result<bool, DiagnosticError> {
        if self.quiescing {
            return Err(DiagnosticError::Quiescing);
        }
        if self.is_closed() {
            return Err(DiagnosticError::Closed);
        }
        if Instant::now() >= self.active_deadline() {
            self.close();
            return Err(DiagnosticError::Expired);
        }
        if self.configuration.phase() != ExchangePhase::CandidateComplete
            || !self.output.is_empty()
            || self.control.output().is_some()
        {
            return Err(DiagnosticError::Bootstrap(BootstrapError::OutputPending));
        }
        if self.polls >= self.policy.polls() {
            self.budget = Some(DiagnosticBudget::Polls);
            self.close();
            return Err(DiagnosticError::Budget);
        }
        self.polls += 1;
        if self.bootstrap.ready_for_actions()
            && self.bootstrap.queued_bootstrap() == 0
            && self.bootstrap.gameplay().queued_outputs() == 0
        {
            if let Err(error) = self.enter_play() {
                self.close();
                return Err(error);
            }
        }
        self.bootstrap.tick().map_err(DiagnosticError::Bootstrap)
    }
}

// Original first-slice policy: explicit nonempty namespace/path, at most128
// ASCII bytes. No allocation, lookup, registration or retained payload data.
fn custom_channel(identifier: &str) -> bool {
    if identifier.len() > 128 {
        return false;
    }
    let Some((namespace, path)) = identifier.split_once(':') else {
        return false;
    };
    let common =
        |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.-".contains(&byte);
    !namespace.is_empty()
        && !path.is_empty()
        && namespace.bytes().all(common)
        && path.bytes().all(|byte| common(byte) || byte == b'/')
}

#[cfg(test)]
#[path = "railway60_tests.rs"]
mod railway60_tests;
