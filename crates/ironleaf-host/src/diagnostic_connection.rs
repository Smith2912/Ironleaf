//! Original caller-transport drivers. These facades never authenticate or admit a peer.
//! Callbacks must be nonblocking. Deadline checks use the local monotonic clock;
//! expiry is cooperative, not a timer or process-containment guarantee.
use crate::candidate_bootstrap::{
    BootstrapError, BootstrapOutput, CandidateBootstrap, MAXIMUM_BOOTSTRAP_BYTES,
};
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
    frame::{FrameLimits, decode_compressed, decode_uncompressed, encode_compressed},
    primitive::encode_varint,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

const INPUT: usize = 4101;
const OUTPUT: usize = MAXIMUM_BOOTSTRAP_BYTES + 10;
const MAXIMUM_CONFIGURATION_PLAN_BYTES: usize = 1_048_576;

/// Opaque owner-local custody pair. It is not authentication or readiness.
pub struct HostTerminalFence {
    identity: Arc<()>,
}
pub struct HostTerminalResolver {
    identity: Arc<()>,
}
pub fn host_terminal_pair() -> (HostTerminalFence, HostTerminalResolver) {
    let identity = Arc::new(());
    (
        HostTerminalFence {
            identity: Arc::clone(&identity),
        },
        HostTerminalResolver { identity },
    )
}

/// Owns the exact bounded login segment while a fenced constructor prepares.
/// Invalid bounds remain owned and are refused by that constructor.
pub struct RetainedLoginTail {
    bytes: [u8; 4096],
    start: usize,
    end: usize,
}
impl RetainedLoginTail {
    pub fn new(bytes: [u8; 4096], start: usize, end: usize) -> Self {
        Self { bytes, start, end }
    }
    fn slice(&self) -> Option<&[u8]> {
        self.bytes.get(self.start..self.end)
    }
}

/// Inputs and any partially prepared state remain in the same allocation.
/// Allocation occurs at constructor entry, before validation or I/O preparation;
/// ordinary allocation failure may abort and is not an owning error.
struct FencedBuildState<T: BoundedTransport, A: SessionAuthority> {
    transport: T,
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap<A>,
    deadline: Instant,
    plan: Option<GuardedConfigurationPlan>,
    fence: HostTerminalFence,
    tail: RetainedLoginTail,
    guarded: bool,
    input: Vec<u8>,
    output: Vec<u8>,
    control: Option<crate::keepalive::KeepAlive>,
}
/// Opaque failure owner. It never releases its transport to a caller.
pub struct FencedBuildFailure<T: BoundedTransport, A: SessionAuthority> {
    state: Box<FencedBuildState<T, A>>,
    error: DiagnosticError,
}
impl<T: BoundedTransport, A: SessionAuthority> std::fmt::Debug for FencedBuildFailure<T, A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FencedBuildFailure")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}
impl<T: BoundedTransport, A: SessionAuthority> FencedBuildFailure<T, A> {
    /// Shared view only: generic transports may have interior-mutating APIs;
    /// native custody relies on the concrete transport's private interface.
    pub fn transport(&self) -> &T {
        &self.state.transport
    }
    pub fn error(&self) -> &DiagnosticError {
        &self.error
    }
    pub fn freeze(self) -> FrozenUnstartedHost<A> {
        let FencedBuildFailure { state, error } = self;
        let FencedBuildState {
            transport,
            configuration,
            bootstrap,
            plan,
            fence,
            tail,
            input,
            output,
            control,
            deadline: _,
            guarded: _,
        } = *state;
        drop(transport); // Generic Drop is not proof of socket closure.
        FrozenUnstartedHost {
            configuration,
            bootstrap,
            plan,
            fence,
            tail,
            input,
            output,
            control,
            error: Some(error),
        }
    }
}
#[must_use = "unstarted host custody remains unresolved"]
pub struct FrozenUnstartedHost<A: SessionAuthority> {
    configuration: ConfigurationExchange,
    bootstrap: CandidateBootstrap<A>,
    plan: Option<GuardedConfigurationPlan>,
    fence: HostTerminalFence,
    tail: RetainedLoginTail,
    input: Vec<u8>,
    output: Vec<u8>,
    control: Option<crate::keepalive::KeepAlive>,
    error: Option<DiagnosticError>,
}
impl<A: SessionAuthority> std::fmt::Debug for FrozenUnstartedHost<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrozenUnstartedHost")
            .field("configuration_phase", &self.configuration.phase())
            .field("plan_retained", &self.plan.is_some())
            .field("control_retained", &self.control.is_some())
            .field("retained_counts", &self.retained_counts())
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}
impl<A: SessionAuthority> FrozenUnstartedHost<A> {
    /// Retain original not-yet-constructed inputs after native custody was
    /// separately closed locally. This does not certify closure or settlement.
    pub fn retain_unstarted(
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        plan: Option<GuardedConfigurationPlan>,
        fence: HostTerminalFence,
        tail: RetainedLoginTail,
    ) -> Self {
        Self {
            configuration,
            bootstrap,
            plan,
            fence,
            tail,
            input: Vec::new(),
            output: Vec::new(),
            control: None,
            error: None,
        }
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        Arc::ptr_eq(&self.fence.identity, &resolver.identity)
    }
    pub fn error(&self) -> Option<&DiagnosticError> {
        self.error.as_ref()
    }
    pub fn retained_counts(&self) -> (usize, usize, usize, usize) {
        (
            self.tail.slice().map_or(0, <[u8]>::len),
            self.input.len(),
            self.output.len(),
            self.bootstrap.queued_bootstrap() + self.bootstrap.gameplay().queued_outputs(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteSource {
    Configuration,
    Frame,
    Control,
    Shutdown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteOutcome {
    Offered,
    Pending,
    Bytes(usize),
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WriteAttempt {
    source: WriteSource,
    offset: Option<usize>,
    offered: usize,
    outcome: WriteOutcome,
}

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
    digest: Option<DigestPlanV1>,
}
impl GuardedConfigurationPlan {
    /// Bounded transcript lengths for custody diagnostics, not qualification.
    pub fn retained_lengths(&self) -> (usize, usize) {
        (
            self.expected_offer.len(),
            self.expected_data_and_finish.len(),
        )
    }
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
            digest: None,
        })
    }

    /// Carries an independently supplied commitment; it grants no authority.
    pub fn from_digest(digest: DigestPlanV1) -> Self {
        Self {
            expected_offer: Vec::new(),
            expected_data_and_finish: Vec::new(),
            digest: Some(digest),
        }
    }

    /// Check a digest plan before any configuration output; byte plans retain
    /// their existing later comparison behavior.
    pub fn preflight(&self, configuration: &ConfigurationExchange) -> Result<(), DiagnosticError> {
        if let Some(digest) = &self.digest {
            if !configuration
                .compare_digest_pre_offer(digest)
                .map_err(DiagnosticError::Configuration)?
            {
                return Err(DiagnosticError::ConfigurationPlanMismatch);
            }
        }
        Ok(())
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

/// Sole model-free transport and protocol state. It grants no admission or model authority.
struct ConnectionCore<T: CandidateTransport> {
    policy: SessionPolicy,
    rate: Option<FrameRate>,
    play_work_deadline: Instant,
    pre_probe_input_bytes: usize,
    quiescing: bool,
    quiesce_drained: bool,
    control: crate::keepalive::KeepAlive,
    clock_origin: Instant,
    control_clock_offset_ns: u64,
    #[cfg(test)]
    clock_override: Option<u64>,
    transport: Option<T>,
    terminal_fence: Option<HostTerminalFence>,
    configuration: ConfigurationExchange,
    configuration_plan: Option<GuardedConfigurationPlan>,
    digest_plan: Option<DigestPlanV1>,
    configuration_plan_mode: ConfigurationPlanMode,
    last_write_attempt: Option<WriteAttempt>,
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
    initial_selected_slot: Option<u8>,
    actions: usize,
    last_frame: Option<InboundFrameMetadata>,
    budget: Option<DiagnosticBudget>,
    input_bytes_at_close: Option<usize>,
    shutdown: Vec<u8>,
    shutdown_offset: usize,
    shutdown_done: bool,
    compression_threshold: Option<usize>,
    control_output: [u8; 32],
    control_len: u8,
    control_offset: u8,
    control_raw_len: u8,
    control_raw_acked: u8,
}
/// Owned inputs; the exact fence and transport remain together on all refusals.
struct CoreOnlyBuildState<T: BoundedTransport> {
    transport: Option<T>,
    configuration: ConfigurationExchange,
    policy: SessionPolicy,
    deadline: Instant,
    tail: RetainedLoginTail,
    plan: Option<GuardedConfigurationPlan>,
    fence: HostTerminalFence,
    input: Vec<u8>,
    output: Vec<u8>,
    control: Option<crate::keepalive::KeepAlive>,
}

/// Allocate before processing a LoginFinished ACK; no authentication is implied.
#[must_use = "unfilled allocation has not transferred custody"]
pub struct VacantFencedCore<T: BoundedTransport> {
    slot: StableBuildSlot<T>,
    core_slot: Vec<ConnectionCore<T>>,
}
struct StableBuildSlot<T: BoundedTransport>(Vec<Option<CoreOnlyBuildState<T>>>);
impl<T: BoundedTransport> std::ops::Deref for StableBuildSlot<T> {
    type Target = Option<CoreOnlyBuildState<T>>;
    fn deref(&self) -> &Self::Target {
        &self.0[0]
    }
}
impl<T: BoundedTransport> std::ops::DerefMut for StableBuildSlot<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0[0]
    }
}
impl<T: BoundedTransport> AsRef<Option<CoreOnlyBuildState<T>>> for StableBuildSlot<T> {
    fn as_ref(&self) -> &Option<CoreOnlyBuildState<T>> {
        &self.0[0]
    }
}
impl<T: BoundedTransport> AsMut<Option<CoreOnlyBuildState<T>>> for StableBuildSlot<T> {
    fn as_mut(&mut self) -> &mut Option<CoreOnlyBuildState<T>> {
        &mut self.0[0]
    }
}
struct StableCore<T: CandidateTransport>(Vec<ConnectionCore<T>>);
impl<T: CandidateTransport> std::ops::Deref for StableCore<T> {
    type Target = ConnectionCore<T>;
    fn deref(&self) -> &Self::Target {
        &self.0[0]
    }
}
impl<T: CandidateTransport> std::ops::DerefMut for StableCore<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0[0]
    }
}
/// The existing model-free core, without a readiness or output API.
#[must_use = "fenced core custody is not settled by dropping"]
pub struct ConfigurationOnly<T: BoundedTransport> {
    core: StableCore<T>,
}
/// Opaque retained configuration core. This owner cannot poll or expose the
/// transport. Dropping it is not native closure, delivery, or settlement.
#[must_use = "frozen core custody is not settled by dropping"]
pub struct FrozenConfiguration<T: BoundedTransport> {
    core: StableCore<T>,
}
impl<T: BoundedTransport> FrozenConfiguration<T> {
    /// Compare the actual retained fence; this grants no release authority.
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.core
            .terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
}
/// Opaque owning failure; the original transport remains borrowed, never replaced.
#[must_use = "failed core retains unresolved transport and fence"]
pub struct CoreOnlyBuildFailure<T: BoundedTransport> {
    slot: StableBuildSlot<T>,
    error: DiagnosticError,
}
/// Explicit owned handoff inputs; none are authentication evidence by themselves.
pub struct FencedCoreInputs<T: BoundedTransport> {
    pub transport: T,
    pub configuration: ConfigurationExchange,
    pub policy: SessionPolicy,
    pub deadline: Instant,
    pub tail: RetainedLoginTail,
    pub plan: Option<GuardedConfigurationPlan>,
    pub fence: HostTerminalFence,
}
impl<T: BoundedTransport> VacantFencedCore<T> {
    /// Reserve both separately typed owners before external side effects.
    pub fn try_reserve(maximum_bytes: usize) -> Result<Self, DiagnosticError> {
        let mut build_slot = Vec::<Option<CoreOnlyBuildState<T>>>::new();
        build_slot
            .try_reserve_exact(1)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        let build_bytes = build_slot
            .capacity()
            .checked_mul(std::mem::size_of::<Option<CoreOnlyBuildState<T>>>())
            .ok_or(DiagnosticError::Budget)?;
        let remaining = maximum_bytes
            .checked_sub(build_bytes)
            .ok_or(DiagnosticError::Budget)?;
        let mut core_slot = Vec::<ConnectionCore<T>>::new();
        core_slot
            .try_reserve_exact(1)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        let bytes = core_slot
            .capacity()
            .checked_mul(std::mem::size_of::<ConnectionCore<T>>())
            .ok_or(DiagnosticError::Budget)?;
        if bytes > remaining {
            return Err(DiagnosticError::Budget);
        }
        build_slot.push(None);
        Ok(Self {
            slot: StableBuildSlot(build_slot),
            core_slot,
        })
    }
    pub fn reserved_core_bytes(&self) -> Option<usize> {
        let core = self
            .core_slot
            .capacity()
            .checked_mul(std::mem::size_of::<ConnectionCore<T>>())?;
        let build = self
            .slot
            .0
            .capacity()
            .checked_mul(std::mem::size_of::<Option<CoreOnlyBuildState<T>>>())?;
        core.checked_add(build)
    }
    /// Fill the existing allocation without an allocation or fallible operation.
    pub fn fill(mut self, input: FencedCoreInputs<T>) -> FilledFencedCore<T> {
        let FencedCoreInputs {
            transport,
            configuration,
            policy,
            deadline,
            tail,
            plan,
            fence,
        } = input;
        *self.slot = Some(CoreOnlyBuildState {
            transport: Some(transport),
            configuration,
            policy,
            deadline,
            tail,
            plan,
            fence,
            input: Vec::new(),
            output: Vec::new(),
            control: None,
        });
        FilledFencedCore {
            slot: self.slot,
            core_slot: self.core_slot,
        }
    }
}
/// Holds the exact transport and host inputs; preparation may refuse with custody.
#[must_use = "filled core retains unresolved transport and fence"]
pub struct FilledFencedCore<T: BoundedTransport> {
    slot: StableBuildSlot<T>,
    core_slot: Vec<ConnectionCore<T>>,
}
impl<T: BoundedTransport> FilledFencedCore<T> {
    /// Original I/O reservations and refusal retention, using the common helper.
    pub fn prepare(mut self) -> Result<ConfigurationOnly<T>, CoreOnlyBuildFailure<T>> {
        match prepare_configuration_core(&mut self.slot) {
            Ok(core) => {
                self.core_slot.push(core);
                Ok(ConfigurationOnly {
                    core: StableCore(self.core_slot),
                })
            }
            Err(error) => Err(CoreOnlyBuildFailure {
                slot: self.slot,
                error,
            }),
        }
    }
}

// Both backings use exactly the same validation, buffer reservations and transfer.
fn prepare_configuration_core<T: BoundedTransport>(
    slot: &mut Option<CoreOnlyBuildState<T>>,
) -> Result<ConnectionCore<T>, DiagnosticError> {
    let prepared = (|| {
        let state = slot.as_mut().ok_or(DiagnosticError::InvalidInitialState)?;
        let bytes = state.tail.slice().ok_or(DiagnosticError::Budget)?;
        if bytes.len() > INPUT || bytes.len() > state.policy.io_bytes() {
            return Err(DiagnosticError::Budget);
        }
        let now = Instant::now();
        if state.deadline <= now
            || state.deadline.duration_since(now)
                > Duration::from_secs(state.policy.whole_seconds())
        {
            return Err(DiagnosticError::InvalidDeadline);
        }
        if !state.configuration.is_initial_output_boundary() {
            return Err(DiagnosticError::InvalidInitialState);
        }
        if state.plan.is_none() {
            return Err(DiagnosticError::ConfigurationPlanUnavailable);
        }
        if let Some(plan) = &state.plan {
            plan.preflight(&state.configuration)?;
        }
        state
            .input
            .try_reserve_exact(INPUT)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        state
            .output
            .try_reserve_exact(OUTPUT)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        state.control = Some(
            crate::keepalive::KeepAlive::with_policy(state.policy)
                .map_err(DiagnosticError::Control)?,
        );
        state.input.extend_from_slice(bytes);
        Ok(now)
    })();
    let now = prepared?;
    let Some(mut state) = slot.take() else {
        return Err(DiagnosticError::InvalidInitialState);
    };
    let transport = match state.transport.take() {
        Some(transport) => transport,
        None => {
            *slot = Some(state);
            return Err(DiagnosticError::Closed);
        }
    };
    let control = match state.control.take() {
        Some(control) => control,
        None => {
            state.transport = Some(transport);
            *slot = Some(state);
            return Err(DiagnosticError::InvalidInitialState);
        }
    };
    let CoreOnlyBuildState {
        transport: _,
        configuration,
        policy,
        deadline,
        tail: _,
        plan,
        fence,
        input,
        output,
        control: _,
    } = state;
    let (plan, digest_plan, configuration_plan_mode) = match plan {
        Some(mut plan) => match plan.digest.take() {
            Some(digest) => (None, Some(digest), ConfigurationPlanMode::DigestPending),
            None => (Some(plan), None, ConfigurationPlanMode::GuardedPending),
        },
        None => (None, None, ConfigurationPlanMode::GuardedPending),
    };
    let bytes = input.len();
    let compression_threshold = configuration.compression_threshold();
    Ok(ConnectionCore {
        policy,
        rate: None,
        play_work_deadline: if policy.play_seconds().is_some() {
            deadline - Duration::from_secs(policy.terminal_seconds())
        } else {
            deadline
        },
        pre_probe_input_bytes: 0,
        quiescing: false,
        quiesce_drained: false,
        control,
        clock_origin: now,
        control_clock_offset_ns: 0,
        #[cfg(test)]
        clock_override: None,
        transport: Some(transport),
        terminal_fence: Some(fence),
        configuration,
        configuration_plan: plan,
        digest_plan,
        configuration_plan_mode,
        last_write_attempt: None,
        input,
        output,
        offset: 0,
        deadline,
        polls: 0,
        frames: 0,
        bytes,
        hooks: Some(SessionHooks {
            begin_play: T::begin_play,
            before_action: T::before_action,
        }),
        play_started: false,
        initial_player_input: None,
        initial_selected_slot: None,
        actions: 0,
        last_frame: None,
        budget: None,
        input_bytes_at_close: None,
        shutdown: Vec::new(),
        shutdown_offset: 0,
        shutdown_done: false,
        compression_threshold,
        control_output: [0; 32],
        control_len: 0,
        control_offset: 0,
        control_raw_len: 0,
        control_raw_acked: 0,
    })
}

impl<T: BoundedTransport> CoreOnlyBuildFailure<T> {
    pub fn error(&self) -> &DiagnosticError {
        &self.error
    }
    /// Locally drop the retained transport once; all host inputs, fence and
    /// partial buffers remain here. This proves neither closure nor delivery.
    pub fn stop_local(&mut self, resolver: &HostTerminalResolver) -> bool {
        if !self.matches_terminal_resolver(resolver) {
            return false;
        }
        self.slot
            .as_mut()
            .as_mut()
            .and_then(|state| state.transport.take())
            .is_some()
    }
    /// Compare only the actual retained host fence and resolver identity.
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.slot
            .as_ref()
            .as_ref()
            .is_some_and(|state| Arc::ptr_eq(&state.fence.identity, &resolver.identity))
    }
}
/// Configuration-only progress never grants Play, readiness or model authority.
#[derive(Debug)]
pub enum ConfigurationOnlyProgress {
    Poll(DiagnosticProgress),
    Held,
}
/// A transport-specific observation, not a host authentication capability.
/// Implementations can be provided by callers; trust requires a concrete type.
pub trait ConfigurationTransportObservation {
    type Custody;

    fn observes_live_custody(&self, custody: &Self::Custody) -> bool;
}

impl<T: BoundedTransport + ConfigurationTransportObservation> ConfigurationOnly<T> {
    /// Observe only the transport retained by this core. Missing transport fails closed.
    pub fn observes_live_custody(&self, custody: &T::Custody) -> bool {
        self.core
            .transport
            .as_ref()
            .is_some_and(|transport| transport.observes_live_custody(custody))
    }
}

impl<T: BoundedTransport> ConfigurationOnly<T> {
    /// Stop exposing the polling interface while retaining the entire actual
    /// core and transport. No I/O, closure or settlement is performed.
    pub fn freeze(self) -> FrozenConfiguration<T> {
        FrozenConfiguration { core: self.core }
    }

    /// Reuse the sole core and retain it on every error. No Play transition is possible.
    pub fn poll(&mut self) -> Result<ConfigurationOnlyProgress, DiagnosticError> {
        poll_configuration_core(&mut self.core)
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.core
            .terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
    /// Local transport drop preserves the remaining core and does not prove
    /// native closure, successful output, peer receipt or settlement.
    pub fn stop_local(&mut self) {
        stop_configuration_core(&mut self.core);
    }
}
/// One preflight allocation; only the staging and host *phases* overlap.
/// The live authenticated admission must leave staging before host activation.
#[must_use = "carrier custody is not settlement"]
pub struct PreAuthCarrier<S, T: BoundedTransport> {
    cells: Vec<PreAuthCell<S, T>>,
}
// PreAuthCarrier reserves one inline PreAuthCell upfront so Stage -> Host
// transitions without a post-authentication heap allocation.
#[allow(clippy::large_enum_variant)]
enum PreAuthCell<S, T: BoundedTransport> {
    Stage(Option<S>),
    Host {
        build: Option<CoreOnlyBuildState<T>>,
        core: Option<ConnectionCore<T>>,
    },
}
impl<S, T: BoundedTransport> PreAuthCarrier<S, T> {
    pub fn try_reserve(limit: usize) -> Result<Self, DiagnosticError> {
        if std::mem::size_of::<PreAuthCell<S, T>>() > limit {
            return Err(DiagnosticError::Budget);
        }
        let mut cells = Vec::new();
        cells
            .try_reserve_exact(1)
            .map_err(|_| DiagnosticError::AllocationCapacity)?;
        let bytes = cells
            .capacity()
            .checked_mul(std::mem::size_of::<PreAuthCell<S, T>>())
            .ok_or(DiagnosticError::Budget)?;
        if bytes > limit {
            return Err(DiagnosticError::Budget);
        }
        cells.push(PreAuthCell::Stage(None));
        Ok(Self { cells })
    }
    pub fn element_bytes() -> usize {
        std::mem::size_of::<PreAuthCell<S, T>>()
    }
    pub fn reserved_bytes(&self) -> Option<usize> {
        self.cells.capacity().checked_mul(Self::element_bytes())
    }
    pub fn is_stage(&self) -> bool {
        matches!(self.cells.first(), Some(PreAuthCell::Stage(_)))
    }
    pub fn stage(&self) -> Option<&S> {
        match self.cells.first()? {
            PreAuthCell::Stage(value) => value.as_ref(),
            _ => None,
        }
    }
    pub fn stage_mut(&mut self) -> Option<&mut S> {
        match self.cells.first_mut()? {
            PreAuthCell::Stage(value) => value.as_mut(),
            _ => None,
        }
    }
    /// Borrow only the staging place; never exposes host internals or permits growth.
    /// A caller may bind a checked vacant-slot capability to this exclusive borrow.
    pub fn staging_place(&mut self) -> Option<&mut Option<S>> {
        match self.cells.first_mut()? {
            PreAuthCell::Stage(value) => Some(value),
            _ => None,
        }
    }
    pub fn insert_stage(&mut self, value: S) -> Result<(), S> {
        match self.cells.first_mut() {
            Some(PreAuthCell::Stage(slot)) if slot.is_none() => {
                *slot = Some(value);
                Ok(())
            }
            _ => Err(value),
        }
    }
    pub fn take_stage(&mut self) -> Option<S> {
        match self.cells.first_mut()? {
            PreAuthCell::Stage(value) => value.take(),
            _ => None,
        }
    }
    pub fn into_host(mut self) -> Result<CarrierVacant<S, T>, Self> {
        if !matches!(self.cells.first(), Some(PreAuthCell::Stage(None))) {
            return Err(self);
        }
        self.cells[0] = PreAuthCell::Host {
            build: None,
            core: None,
        };
        Ok(CarrierVacant { carrier: self })
    }
}
#[must_use = "vacant carrier has not transferred custody"]
pub struct CarrierVacant<S, T: BoundedTransport> {
    carrier: PreAuthCarrier<S, T>,
}
#[must_use = "filled carrier retains the exact transport"]
pub struct CarrierFilled<S, T: BoundedTransport> {
    carrier: PreAuthCarrier<S, T>,
}
#[must_use = "carrier failure retains unresolved transport and fence"]
pub struct CarrierBuildFailure<S, T: BoundedTransport> {
    carrier: PreAuthCarrier<S, T>,
    error: DiagnosticError,
}
#[must_use = "carrier core custody is not settled by dropping"]
pub struct CarrierConfigurationOnly<S, T: BoundedTransport> {
    carrier: PreAuthCarrier<S, T>,
}
#[must_use = "frozen carrier retains unresolved custody"]
pub struct CarrierFrozenConfiguration<S, T: BoundedTransport> {
    carrier: PreAuthCarrier<S, T>,
}
impl<S, T: BoundedTransport> CarrierVacant<S, T> {
    pub fn fill(mut self, input: FencedCoreInputs<T>) -> CarrierFilled<S, T> {
        let FencedCoreInputs {
            transport,
            configuration,
            policy,
            deadline,
            tail,
            plan,
            fence,
        } = input;
        if let PreAuthCell::Host { build, .. } = &mut self.carrier.cells[0] {
            *build = Some(CoreOnlyBuildState {
                transport: Some(transport),
                configuration,
                policy,
                deadline,
                tail,
                plan,
                fence,
                input: Vec::new(),
                output: Vec::new(),
                control: None,
            });
        } else {
            unreachable!("private vacant carrier invariant");
        }
        CarrierFilled {
            carrier: self.carrier,
        }
    }
}
impl<S, T: BoundedTransport> CarrierFilled<S, T> {
    pub fn prepare(mut self) -> Result<CarrierConfigurationOnly<S, T>, CarrierBuildFailure<S, T>> {
        let result = match &mut self.carrier.cells[0] {
            PreAuthCell::Host { build, core } => {
                prepare_configuration_core(build).map(|value| *core = Some(value))
            }
            _ => Err(DiagnosticError::InvalidInitialState),
        };
        match result {
            Ok(()) => Ok(CarrierConfigurationOnly {
                carrier: self.carrier,
            }),
            Err(error) => Err(CarrierBuildFailure {
                carrier: self.carrier,
                error,
            }),
        }
    }
}
impl<S, T: BoundedTransport> CarrierBuildFailure<S, T> {
    pub fn error(&self) -> &DiagnosticError {
        &self.error
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        match &self.carrier.cells[0] {
            PreAuthCell::Host {
                build: Some(state), ..
            } => Arc::ptr_eq(&state.fence.identity, &resolver.identity),
            _ => false,
        }
    }
    pub fn stop_local(&mut self, resolver: &HostTerminalResolver) -> bool {
        if !self.matches_terminal_resolver(resolver) {
            return false;
        }
        match &mut self.carrier.cells[0] {
            PreAuthCell::Host {
                build: Some(state), ..
            } => state.transport.take().is_some(),
            _ => false,
        }
    }
}
impl<S, T: BoundedTransport> CarrierConfigurationOnly<S, T> {
    fn core(&self) -> &ConnectionCore<T> {
        match &self.carrier.cells[0] {
            PreAuthCell::Host {
                core: Some(core), ..
            } => core,
            _ => unreachable!("private prepared carrier invariant"),
        }
    }
    fn core_mut(&mut self) -> &mut ConnectionCore<T> {
        match &mut self.carrier.cells[0] {
            PreAuthCell::Host {
                core: Some(core), ..
            } => core,
            _ => unreachable!("private prepared carrier invariant"),
        }
    }
    pub fn poll(&mut self) -> Result<ConfigurationOnlyProgress, DiagnosticError> {
        poll_configuration_core(self.core_mut())
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.core()
            .terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
    pub fn stop_local(&mut self) {
        stop_configuration_core(self.core_mut());
    }
    pub fn freeze(self) -> CarrierFrozenConfiguration<S, T> {
        CarrierFrozenConfiguration {
            carrier: self.carrier,
        }
    }
}
impl<S, T: BoundedTransport> CarrierFrozenConfiguration<S, T> {
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        match &self.carrier.cells[0] {
            PreAuthCell::Host {
                core: Some(core), ..
            } => core
                .terminal_fence
                .as_ref()
                .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity)),
            _ => false,
        }
    }
}
fn poll_configuration_core<T: BoundedTransport>(
    core: &mut ConnectionCore<T>,
) -> Result<ConfigurationOnlyProgress, DiagnosticError> {
    core.begin_poll()?;
    core.poll_control(false)?;
    if core.configuration.phase() == ExchangePhase::CandidateComplete {
        return Ok(ConfigurationOnlyProgress::Held);
    }
    core.poll_configuration(true)
        .map(ConfigurationOnlyProgress::Poll)
}
fn stop_configuration_core<T: BoundedTransport>(core: &mut ConnectionCore<T>) {
    if core.transport.is_some() {
        core.input_bytes_at_close = Some(core.input.len());
    }
    core.transport.take();
}

/// Owning a caller transport establishes only diagnostic association. No socket,
/// HTTP receipt, identity, cipher, same-peer or network-admission proof is produced.
pub struct DiagnosticConnection<T: CandidateTransport, A: SessionAuthority = OwnedSliceAuthority> {
    core: ConnectionCore<T>,
    bootstrap: CandidateBootstrap<A>,
    staged_packet: Option<BootstrapOutput>,
}
impl<T: CandidateTransport> ConnectionCore<T> {
    /// Classify a configuration frame in its current phase. A transition with
    /// retained trailing input is refused while the original bootstrap is pending.
    fn dispatch_configuration(&mut self, bootstrap_pending: bool) -> Result<bool, DiagnosticError> {
        let peek_limits = FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        };
        match self.compression_threshold {
            None => {
                if let Ok(Some(frame)) = decode_uncompressed(&self.input, peek_limits) {
                    self.last_frame = Some(InboundFrameMetadata {
                        configuration: true,
                        id: frame.id,
                        payload_bytes: frame.payload.len(),
                    });
                }
            }
            Some(threshold) => {
                if let Ok(Some(frame)) = decode_compressed(&self.input, threshold, peek_limits) {
                    self.last_frame = Some(InboundFrameMetadata {
                        configuration: true,
                        id: frame.id,
                        payload_bytes: frame.payload.len(),
                    });
                }
            }
        }
        let consumed = self
            .configuration
            .receive_consumed(&self.input)
            .map_err(DiagnosticError::Configuration)?;
        if let Some(n) = consumed {
            if self.input.len() > n
                && self.configuration.phase() == ExchangePhase::CandidateComplete
                && bootstrap_pending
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
    /// Preserve classification-before-output for fragmented retained input and
    /// check the original guarded configuration plan before any output drain.
    fn configuration_before_output(
        &mut self,
        bootstrap_pending: bool,
    ) -> Result<(bool, bool), DiagnosticError> {
        let retained = !self.quiescing
            && self.configuration.phase() != ExchangePhase::CandidateComplete
            && !self.input.is_empty();
        if retained && self.dispatch_configuration(bootstrap_pending)? {
            return Ok((retained, true));
        }
        self.verify_configuration_plan()?;
        Ok((retained, false))
    }
    /// The one configuration-phase poll body. The caller has already charged
    /// the poll and checked control; on error it retains its normal close duty.
    /// No bootstrap, Play transition, or readiness is created here.
    fn poll_configuration(
        &mut self,
        bootstrap_pending: bool,
    ) -> Result<DiagnosticProgress, DiagnosticError> {
        let (retained, classified) = self.configuration_before_output(bootstrap_pending)?;
        if classified {
            return Ok(DiagnosticProgress::Input);
        }
        // The legacy stage_output is a no-op while configuration is incomplete.
        if let Some(progress) = self.write_once(retained)? {
            return Ok(progress);
        }
        if self.quiescing {
            self.quiesce_drained = true;
            return Ok(DiagnosticProgress::Quiesced);
        }
        if self.dispatch_configuration(bootstrap_pending)? {
            return Ok(DiagnosticProgress::Input);
        }
        match self.read_once()? {
            ReadResult::Pending => Ok(DiagnosticProgress::Pending),
            ReadResult::Eof => Err(DiagnosticError::Eof),
            ReadResult::Bytes(_) => {
                if self.dispatch_configuration(bootstrap_pending)? {
                    Ok(DiagnosticProgress::Input)
                } else {
                    Ok(DiagnosticProgress::Pending)
                }
            }
        }
    }
    /// Start exactly one poll before any protocol output or input is consumed.
    fn begin_poll(&mut self) -> Result<(), DiagnosticError> {
        if self.transport.is_none() {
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
        Ok(())
    }
    /// One local transport write at most; the model owner is not accessible here.
    fn write_once(
        &mut self,
        retained_configuration: bool,
    ) -> Result<Option<DiagnosticProgress>, DiagnosticError> {
        let mut writing_control = false;
        let mut write_source = WriteSource::Configuration;
        let source = if retained_configuration {
            None
        } else if let Some(bytes) = self.configuration.peek_output() {
            Some(bytes)
        } else if !self.output.is_empty() {
            write_source = WriteSource::Frame;
            Some(&self.output[self.offset..])
        } else {
            writing_control = true;
            write_source = WriteSource::Control;
            if let Some(threshold) = self.compression_threshold {
                if self.control_len == 0 {
                    if let Some(raw) = self.control.output() {
                        let parsed = decode_uncompressed(
                            raw,
                            FrameLimits {
                                maximum_body_bytes: 64,
                                maximum_length_prefix_bytes: 3,
                            },
                        )
                        .map_err(DiagnosticError::Frame)?
                        .ok_or(DiagnosticError::InvalidInitialState)?;
                        let compressed = encode_compressed(
                            parsed.id,
                            parsed.payload,
                            threshold,
                            FrameLimits {
                                maximum_body_bytes: 64,
                                maximum_length_prefix_bytes: 5,
                            },
                        )
                        .map_err(DiagnosticError::Frame)?;
                        if compressed.len() > self.control_output.len()
                            || raw.len() > usize::from(u8::MAX)
                        {
                            return Err(DiagnosticError::Budget);
                        }
                        self.control_output[..compressed.len()].copy_from_slice(&compressed);
                        self.control_len = compressed.len() as u8;
                        self.control_offset = 0;
                        self.control_raw_len = raw.len() as u8;
                        self.control_raw_acked = 0;
                    }
                }
                if self.control_offset < self.control_len {
                    Some(
                        &self.control_output
                            [usize::from(self.control_offset)..usize::from(self.control_len)],
                    )
                } else {
                    None
                }
            } else {
                self.control.output()
            }
        };
        if let Some(source) = source {
            self.quiesce_drained = false;
            let source = &source[..source
                .len()
                .min(4096)
                .min(self.policy.io_bytes() - self.bytes)];
            let length = source.len();
            self.last_write_attempt = Some(WriteAttempt {
                source: write_source,
                offset: if write_source == WriteSource::Frame {
                    Some(self.offset)
                } else {
                    None
                },
                offered: length,
                outcome: WriteOutcome::Offered,
            });
            let written = match self
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?
                .write(source)
            {
                Ok(value) => value,
                Err(_) => {
                    if let Some(attempt) = &mut self.last_write_attempt {
                        attempt.outcome = WriteOutcome::Unknown;
                    }
                    return Err(DiagnosticError::Transport);
                }
            };
            if let Some(attempt) = &mut self.last_write_attempt {
                attempt.outcome = match written {
                    WriteResult::Pending => WriteOutcome::Pending,
                    WriteResult::Bytes(n) if n > 0 && n <= length => WriteOutcome::Bytes(n),
                    WriteResult::Bytes(_) => WriteOutcome::Unknown,
                };
            }
            if Instant::now() >= self.active_deadline() {
                return Err(DiagnosticError::Expired);
            }
            match written {
                WriteResult::Pending => return Ok(Some(DiagnosticProgress::Pending)),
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
                        let now = self.control_now();
                        if self.compression_threshold.is_some() {
                            self.control_offset += n as u8;
                            let target_ack = if self.control_offset == self.control_len {
                                self.control_raw_len
                            } else {
                                let scaled = (usize::from(self.control_offset)
                                    * usize::from(self.control_raw_len))
                                    / usize::from(self.control_len);
                                (scaled.min(usize::from(self.control_raw_len.saturating_sub(1))))
                                    as u8
                            };
                            let delta = target_ack.saturating_sub(self.control_raw_acked);
                            if delta > 0 {
                                self.control
                                    .written(usize::from(delta), now)
                                    .map_err(DiagnosticError::Control)?;
                                self.control_raw_acked = target_ack;
                            }
                            if self.control_offset == self.control_len {
                                self.control_len = 0;
                                self.control_offset = 0;
                                self.control_raw_len = 0;
                                self.control_raw_acked = 0;
                            }
                        } else {
                            self.control
                                .written(n, now)
                                .map_err(DiagnosticError::Control)?;
                        }
                    } else {
                        self.offset += n;
                        if self.offset == self.output.len() {
                            self.output.clear();
                            self.offset = 0;
                        }
                    }
                    return Ok(Some(DiagnosticProgress::Output));
                }
            }
        }
        Ok(None)
    }
    /// At most one bounded read; bytes are retained before returning to dispatch.
    fn read_once(&mut self) -> Result<ReadResult, DiagnosticError> {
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
            ReadResult::Pending => Ok(ReadResult::Pending),
            ReadResult::Eof => Ok(ReadResult::Eof),
            ReadResult::Bytes(n) => {
                if Instant::now() >= self.active_deadline() {
                    return Err(DiagnosticError::Expired);
                }
                if n == 0 || n > room {
                    return Err(DiagnosticError::InvalidCount);
                }
                self.bytes += n;
                self.input.extend_from_slice(&read[..n]);
                Ok(ReadResult::Bytes(n))
            }
        }
    }
    fn verify_configuration_plan(&mut self) -> Result<(), DiagnosticError> {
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
        Ok(())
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
    fn control_now(&self) -> u64 {
        #[cfg(test)]
        if let Some(now) = self.clock_override {
            return now;
        }
        u64::try_from(self.clock_origin.elapsed().as_nanos())
            .unwrap_or(u64::MAX)
            .saturating_add(self.control_clock_offset_ns)
    }
    /// `ready` is computed privately from the actual facade/model for this poll.
    fn poll_control(&mut self, ready: bool) -> Result<(), DiagnosticError> {
        if !self.quiescing {
            let issued_before = self.control.issued();
            let now = self.control_now();
            self.control
                .poll(
                    now,
                    u64::try_from(
                        self.deadline
                            .saturating_duration_since(Instant::now())
                            .as_nanos(),
                    )
                    .unwrap_or(u64::MAX),
                    ready,
                )
                .map_err(DiagnosticError::Control)?;
            if self.control.issued() != issued_before {
                self.pre_probe_input_bytes = self.input.len();
            }
        }
        Ok(())
    }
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
    Unsettled(BoundedConnection<T>),
    Model(ironleaf_integration::fractional_survival::FractionalRetirementFailure),
}
impl<T: BoundedTransport> std::fmt::Debug for TerminalSessionFailure<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TerminalSessionFailure { complete_custody: retained }")
    }
}
pub struct BoundedConnection<T: BoundedTransport, A: SessionAuthority = OwnedSliceAuthority> {
    inner: DiagnosticConnection<T, A>,
}

/// A terminal host owner with no transport or release operation. Dropping the
/// generic transport proves neither native socket closure nor peer delivery.
#[must_use = "unresolved host custody must remain owned until reviewed settlement"]
pub struct FrozenClosedHost {
    terminal_fence: Option<HostTerminalFence>,
    bootstrap: CandidateBootstrap<OwnedSliceAuthority>,
    configuration: ConfigurationExchange,
    configuration_plan: Option<GuardedConfigurationPlan>,
    digest_plan: Option<DigestPlanV1>,
    control: crate::keepalive::KeepAlive,
    input: Vec<u8>,
    output: Vec<u8>,
    offset: usize,
    staged_packet: Option<BootstrapOutput>,
    attempt: Option<WriteAttempt>,
    shutdown: Vec<u8>,
    shutdown_offset: usize,
    shutdown_done: bool,
    diagnostics: BoundedDiagnostics,
    observation: BoundedObservation,
    policy: SessionPolicy,
    deadline: Instant,
    play_work_deadline: Instant,
    rate: Option<FrameRate>,
    pre_probe_input_bytes: usize,
    configuration_plan_mode: ConfigurationPlanMode,
    initial_player_input: Option<u8>,
    initial_selected_slot: Option<u8>,
    clock_origin: Instant,
    quiescing: bool,
    quiesce_drained: bool,
    polls: usize,
    frames: usize,
    bytes: usize,
    play_started: bool,
    actions: usize,
    last_frame: Option<InboundFrameMetadata>,
    budget: Option<DiagnosticBudget>,
    input_bytes_at_close: Option<usize>,
}
impl std::fmt::Debug for FrozenClosedHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrozenClosedHost")
            .field("terminal_fence_installed", &self.terminal_fence.is_some())
            .field("retained_counts", &self.retained_counts())
            .field("configuration_phase", &self.configuration.phase())
            .field(
                "configuration_plan_retained",
                &self.configuration_plan.is_some(),
            )
            .field("digest_plan_retained", &self.digest_plan.is_some())
            .field("output_offset", &self.offset)
            .field("write_attempt", &self.attempt)
            .field("shutdown_offset", &self.shutdown_offset)
            .field("shutdown_done", &self.shutdown_done)
            .field("diagnostics", &self.diagnostics)
            .field("observation", &self.observation)
            .field("policy", &self.policy)
            .field("deadline", &self.deadline)
            .field("play_work_deadline", &self.play_work_deadline)
            .field("rate", &self.rate)
            .field("pre_probe_input_bytes", &self.pre_probe_input_bytes)
            .field("configuration_plan_mode", &self.configuration_plan_mode)
            .field("initial_player_input", &self.initial_player_input)
            .field("initial_selected_slot", &self.initial_selected_slot)
            .field("clock_origin", &self.clock_origin)
            .field("quiescing", &self.quiescing)
            .field("quiesce_drained", &self.quiesce_drained)
            .field("polls", &self.polls)
            .field("frames", &self.frames)
            .field("bytes", &self.bytes)
            .field("play_started", &self.play_started)
            .field("actions", &self.actions)
            .field("last_frame", &self.last_frame)
            .field("budget", &self.budget)
            .field("input_bytes_at_close", &self.input_bytes_at_close)
            .finish_non_exhaustive()
    }
}
#[derive(Debug)]
pub enum RegionPartsError {
    Unsupported(Box<FrozenClosedHost>),
    Retirement(Box<ironleaf_integration::fractional_survival::FractionalRetirementFailure>),
}
impl FrozenClosedHost {
    pub fn play_started(&self) -> bool {
        self.play_started
    }
    #[allow(clippy::type_complexity)]
    pub fn into_region_parts(
        self,
    ) -> Result<
        (
            ironleaf_integration::fractional_survival::FractionalSessionParts,
            u8,
            [f32; 2],
            (u64, u64),
        ),
        RegionPartsError,
    > {
        if !self.play_started
            || !self
                .bootstrap
                .gameplay()
                .host()
                .editor()
                .is_disposable_region()
        {
            return Err(RegionPartsError::Unsupported(Box::new(self)));
        }
        let Some(wear) = self.bootstrap.gameplay().host().resource_wear_totals() else {
            return Err(RegionPartsError::Unsupported(Box::new(self)));
        };
        let selected = self.bootstrap.gameplay().selected_slot();
        let rotation = self.bootstrap.gameplay().rotation();
        let parts = self
            .bootstrap
            .into_session_parts()
            .map_err(|err| RegionPartsError::Retirement(Box::new(err)))?;
        Ok((parts, selected, rotation, wear))
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
    /// Diagnostic counts only; no bytes, mutable model or settlement authority.
    pub fn retained_counts(&self) -> (usize, usize, usize, usize) {
        (
            self.input.len(),
            self.output.len(),
            self.shutdown.len(),
            self.bootstrap.retained_bootstrap()
                + self.bootstrap.gameplay().queued_outputs()
                + usize::from(self.staged_packet.is_some())
                + usize::from(self.configuration.peek_output().is_some())
                + usize::from(self.control.output().is_some()),
        )
    }
}
impl<T: BoundedTransport, A: SessionAuthority> BoundedConnection<T, A> {
    fn output_unsettled(&self) -> bool {
        // There is deliberately no settlement operation in this slice.
        self.inner.core.terminal_fence.is_some()
    }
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
            polls: self.inner.core.polls,
            frames: self.inner.core.frames,
            bytes: self.inner.core.bytes,
            buffered_input_bytes: self.inner.core.input.len(),
            input_bytes_at_close: self.inner.core.input_bytes_at_close,
            bootstrap_queued: self.inner.bootstrap.retained_bootstrap()
                + usize::from(matches!(
                    self.inner.staged_packet.as_ref(),
                    Some(BootstrapOutput::Bootstrap(_))
                )),
            gameplay_queued: self.inner.bootstrap.gameplay().queued_outputs()
                + usize::from(matches!(
                    self.inner.staged_packet.as_ref(),
                    Some(BootstrapOutput::Gameplay(_))
                )),
            loaded: self.inner.bootstrap.loaded(),
            batch_received: self.inner.bootstrap.batch_received(),
            last_frame: self.inner.core.last_frame,
            budget: self.inner.core.budget,
        }
    }
    /// Readonly production-driver evidence. It exposes no transport mutation,
    /// peer receipt, checkpoint claim, or deadline renewal.
    pub fn observation(&self) -> BoundedObservation {
        let configuration = self
            .inner
            .core
            .configuration
            .peek_output()
            .map_or(0, <[u8]>::len);
        let control = if self.inner.core.control_len > self.inner.core.control_offset {
            usize::from(self.inner.core.control_len - self.inner.core.control_offset)
        } else {
            self.inner.core.control.output().map_or(0, <[u8]>::len)
        };
        BoundedObservation {
            configuration_phase: self.inner.core.configuration.phase(),
            play_started: self.inner.core.play_started,
            ready_for_actions: self.inner.bootstrap.ready_for_actions()
                && self.inner.staged_packet.is_none(),
            actions: self.inner.core.actions,
            keepalives_issued: self.inner.core.control.issued(),
            keepalives_accepted: self.inner.core.control.accepted(),
            pending_output_bytes: configuration
                .saturating_add(
                    self.inner
                        .core
                        .output
                        .len()
                        .saturating_sub(self.inner.core.offset),
                )
                .saturating_add(control),
            quiescing: self.inner.core.quiescing,
            quiesce_drained: self.inner.core.quiesce_drained,
            closed: self.inner.is_closed(),
        }
    }
    /// Readonly access for exact transport-owned nonce and cumulative native
    /// usage assertions. No socket/cipher operation is exposed here.
    pub fn work_deadline(&self) -> Instant {
        self.inner.active_deadline()
    }
    pub fn transport(&self) -> Option<&T> {
        self.inner.core.transport.as_ref()
    }
    /// Advances the local keepalive control clock offset for deterministic tests without sleeping.
    #[doc(hidden)]
    pub fn advance_control_clock_for_test(&mut self, delta: Duration) {
        let delta_ns = u64::try_from(delta.as_nanos()).unwrap_or(u64::MAX);
        self.inner.core.control_clock_offset_ns = self
            .inner
            .core
            .control_clock_offset_ns
            .saturating_add(delta_ns);
    }
    /// Caller must supply a separately reviewed Play final-frame contract. This
    /// validates byte custody/framing only, never meaning, peer receipt or save.
    /// Requires prior output-only quiescence and actual Play phase. At most512
    /// bytes/one native final segment; no reads, ticks or renewed deadline.
    pub fn poll_shutdown_frame(&mut self, frame: &[u8]) -> Result<bool, DiagnosticError> {
        if self.inner.is_closed() && self.inner.core.terminal_fence.is_some() {
            return Err(DiagnosticError::Closed);
        }
        let result = (|| {
            if Instant::now() >= self.inner.core.deadline {
                return Err(DiagnosticError::Expired);
            }
            if self.inner.core.shutdown_done {
                return if self.inner.core.shutdown == frame {
                    Ok(true)
                } else {
                    Err(DiagnosticError::ShutdownFrame)
                };
            }
            if !self.inner.core.quiescing
                || !self.inner.core.quiesce_drained
                || !self.inner.core.play_started
                || self.inner.is_closed()
                || self.inner.core.configuration.peek_output().is_some()
                || !self.inner.core.output.is_empty()
                || self.inner.core.control.output().is_some()
            {
                return Err(DiagnosticError::ShutdownFrame);
            }
            if self.inner.core.polls >= self.inner.core.policy.polls()
                || self.inner.core.bytes >= self.inner.core.policy.io_bytes()
            {
                self.inner.core.budget =
                    Some(if self.inner.core.polls >= self.inner.core.policy.polls() {
                        DiagnosticBudget::Polls
                    } else {
                        DiagnosticBudget::Bytes
                    });
                return Err(DiagnosticError::Budget);
            }
            self.inner.core.polls += 1;
            if self.inner.core.shutdown.is_empty() {
                if frame.len()
                    > self
                        .inner
                        .core
                        .policy
                        .io_bytes()
                        .saturating_sub(self.inner.core.bytes)
                {
                    self.inner.core.budget = Some(DiagnosticBudget::Bytes);
                    return Err(DiagnosticError::Budget);
                }
                if frame.is_empty() || frame.len() > 512 {
                    return Err(DiagnosticError::ShutdownFrame);
                }
                let shutdown_limits = FrameLimits {
                    maximum_body_bytes: 511,
                    maximum_length_prefix_bytes: 5,
                };
                let consumed = match self.inner.core.compression_threshold {
                    None => {
                        decode_uncompressed(frame, shutdown_limits)
                            .map_err(DiagnosticError::Frame)?
                            .ok_or(DiagnosticError::ShutdownFrame)?
                            .consumed
                    }
                    Some(threshold) => {
                        decode_compressed(frame, threshold, shutdown_limits)
                            .map_err(DiagnosticError::Frame)?
                            .ok_or(DiagnosticError::ShutdownFrame)?
                            .consumed
                    }
                };
                if consumed != frame.len() {
                    return Err(DiagnosticError::ShutdownFrame);
                }
                self.inner
                    .core
                    .shutdown
                    .try_reserve_exact(frame.len())
                    .map_err(|_| DiagnosticError::AllocationCapacity)?;
                self.inner.core.shutdown.extend_from_slice(frame);
                self.inner
                    .core
                    .transport
                    .as_mut()
                    .ok_or(DiagnosticError::Closed)?
                    .stage_shutdown(frame)
                    .map_err(|_| DiagnosticError::Transport)?;
            } else if self.inner.core.shutdown != frame {
                return Err(DiagnosticError::ShutdownFrame);
            }
            let source = &self.inner.core.shutdown[self.inner.core.shutdown_offset..];
            let offered = source.len();
            self.inner.core.last_write_attempt = Some(WriteAttempt {
                source: WriteSource::Shutdown,
                offset: Some(self.inner.core.shutdown_offset),
                offered,
                outcome: WriteOutcome::Offered,
            });
            let written = match self
                .inner
                .core
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?
                .write_shutdown(source)
            {
                Ok(value) => value,
                Err(_) => {
                    if let Some(attempt) = &mut self.inner.core.last_write_attempt {
                        attempt.outcome = WriteOutcome::Unknown;
                    }
                    return Err(DiagnosticError::Transport);
                }
            };
            if let Some(attempt) = &mut self.inner.core.last_write_attempt {
                attempt.outcome = match written {
                    WriteResult::Pending => WriteOutcome::Pending,
                    WriteResult::Bytes(n)
                        if n > 0
                            && n <= offered
                            && n <= self
                                .inner
                                .core
                                .policy
                                .io_bytes()
                                .saturating_sub(self.inner.core.bytes) =>
                    {
                        WriteOutcome::Bytes(n)
                    }
                    WriteResult::Bytes(_) => WriteOutcome::Unknown,
                };
            }
            match written {
                WriteResult::Pending => Ok(false),
                WriteResult::Bytes(n) => {
                    if n == 0
                        || n > source.len()
                        || n > self
                            .inner
                            .core
                            .policy
                            .io_bytes()
                            .saturating_sub(self.inner.core.bytes)
                    {
                        return Err(DiagnosticError::InvalidCount);
                    }
                    self.inner.core.bytes += n;
                    self.inner.core.shutdown_offset += n;
                    if Instant::now() >= self.inner.core.deadline {
                        return Err(DiagnosticError::Expired);
                    }
                    if self.inner.core.shutdown_offset == self.inner.core.shutdown.len() {
                        self.inner.core.shutdown_done = true;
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
        if self.inner.is_closed() && self.inner.core.terminal_fence.is_some() {
            return Err(DiagnosticError::Closed);
        }
        if !self.inner.core.shutdown.is_empty() && !self.inner.core.shutdown_done {
            return Err(DiagnosticError::ShutdownInProgress);
        }
        self.inner.core.quiescing = true;
        self.inner.poll()
    }
    /// Consume a closed borrowed connection, releasing the resident borrow.
    /// An open driver is returned intact and retains all transport/model custody.
    #[allow(clippy::result_large_err)]
    pub fn release_closed(mut self) -> Result<(), (Self, Option<BootstrapError>)> {
        if !self.is_closed() || self.output_unsettled() {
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
    /// Installs the opaque native custody fence before the connection escapes.
    pub fn new_bounded_fenced(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
        tail: RetainedLoginTail,
        fence: HostTerminalFence,
    ) -> Result<Self, FencedBuildFailure<T, A>> {
        Self::new_bounded_fenced_inner(Box::new(FencedBuildState {
            transport,
            configuration,
            bootstrap,
            deadline,
            tail,
            plan: None,
            fence,
            guarded: false,
            input: Vec::new(),
            output: Vec::new(),
            control: None,
        }))
    }
    pub fn new_bounded_guarded_fenced(
        transport: T,
        configuration: ConfigurationExchange,
        bootstrap: CandidateBootstrap<A>,
        deadline: Instant,
        tail: RetainedLoginTail,
        plan: Option<GuardedConfigurationPlan>,
        fence: HostTerminalFence,
    ) -> Result<Self, FencedBuildFailure<T, A>> {
        Self::new_bounded_fenced_inner(Box::new(FencedBuildState {
            transport,
            configuration,
            bootstrap,
            deadline,
            tail,
            plan,
            fence,
            guarded: true,
            input: Vec::new(),
            output: Vec::new(),
            control: None,
        }))
    }
    fn new_bounded_fenced_inner(
        mut state: Box<FencedBuildState<T, A>>,
    ) -> Result<Self, FencedBuildFailure<T, A>> {
        let prepared = (|| {
            let state = &mut *state;
            if state.guarded && state.plan.is_none() {
                return Err(DiagnosticError::ConfigurationPlanUnavailable);
            }
            if state
                .plan
                .as_ref()
                .is_some_and(|plan| plan.digest.is_some())
            {
                return Err(DiagnosticError::ConfigurationPlanUnavailable);
            }
            let bytes = state.tail.slice().ok_or(DiagnosticError::Budget)?;
            if bytes.len() > INPUT || bytes.len() > state.bootstrap.policy().io_bytes() {
                return Err(DiagnosticError::Budget);
            }
            let now = Instant::now();
            let policy = state.bootstrap.policy();
            let maximum_duration = Duration::from_secs(policy.whole_seconds());
            if state.deadline <= now || state.deadline.duration_since(now) > maximum_duration {
                return Err(DiagnosticError::InvalidDeadline);
            }
            if !state.configuration.is_initial_output_boundary()
                || state.bootstrap.retained_bootstrap() != state.bootstrap.initial_packet_count()
                || state.bootstrap.loaded()
                || state.bootstrap.batch_received()
            {
                return Err(DiagnosticError::InvalidInitialState);
            }
            state
                .input
                .try_reserve_exact(INPUT)
                .map_err(|_| DiagnosticError::AllocationCapacity)?;
            state
                .output
                .try_reserve_exact(OUTPUT)
                .map_err(|_| DiagnosticError::AllocationCapacity)?;
            state.control = Some(
                crate::keepalive::KeepAlive::with_policy(policy)
                    .map_err(DiagnosticError::Control)?,
            );
            state.input.extend_from_slice(bytes);
            Ok((now, policy))
        })();
        let (now, policy) = match prepared {
            Ok(value) => value,
            Err(error) => return Err(FencedBuildFailure { state, error }),
        };
        let control = match state.control.take() {
            Some(value) => value,
            None => {
                return Err(FencedBuildFailure {
                    state,
                    error: DiagnosticError::AllocationCapacity,
                });
            }
        };
        let FencedBuildState {
            transport,
            configuration,
            bootstrap,
            deadline,
            plan,
            fence,
            tail: _,
            guarded: _,
            input,
            output,
            control: _,
        } = *state;
        let configuration_plan_mode = if plan.is_some() {
            ConfigurationPlanMode::GuardedPending
        } else {
            ConfigurationPlanMode::LegacyUnqualified
        };
        let bytes = input.len();
        let compression_threshold = configuration.compression_threshold();
        let inner = DiagnosticConnection {
            bootstrap,
            staged_packet: None,
            core: ConnectionCore {
                policy,
                rate: None,
                play_work_deadline: if policy.play_seconds().is_some() {
                    deadline - Duration::from_secs(policy.terminal_seconds())
                } else {
                    deadline
                },
                pre_probe_input_bytes: 0,
                quiescing: false,
                quiesce_drained: false,
                control,
                clock_origin: now,
                control_clock_offset_ns: 0,
                #[cfg(test)]
                clock_override: None,
                transport: Some(transport),
                terminal_fence: Some(fence),
                configuration,
                configuration_plan: plan,
                digest_plan: None,
                configuration_plan_mode,
                last_write_attempt: None,
                input,
                output,
                offset: 0,
                deadline,
                polls: 0,
                frames: 0,
                bytes,
                hooks: Some(SessionHooks {
                    begin_play: T::begin_play,
                    before_action: T::before_action,
                }),
                play_started: false,
                initial_player_input: None,
                initial_selected_slot: None,
                actions: 0,
                last_frame: None,
                budget: None,
                input_bytes_at_close: None,
                shutdown: Vec::new(),
                shutdown_offset: 0,
                shutdown_done: false,
                compression_threshold,
                control_output: [0; 32],
                control_len: 0,
                control_offset: 0,
                control_raw_len: 0,
                control_raw_acked: 0,
            },
        };
        Ok(Self { inner })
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
        result.inner.core.digest_plan = Some(plan);
        result.inner.core.configuration_plan_mode = ConfigurationPlanMode::DigestPending;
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
        inner.core.input.extend_from_slice(retained_input);
        inner.core.bytes = retained_input.len();
        Ok(Self { inner })
    }
    pub fn bootstrap(&self) -> &CandidateBootstrap<A> {
        self.inner.bootstrap()
    }
    /// Exact deployed session-loop gate, shared with framed cadence tests.
    /// This extraction intentionally does not yet include retained transport
    /// output; the existing tick operation still refuses that output itself.
    pub fn scheduling_ready(&self) -> bool {
        self.bootstrap().ready_for_actions()
            && self.inner.staged_packet.is_none()
            && self.bootstrap().queued_bootstrap() == 0
            && self.bootstrap().gameplay().queued_outputs() == 0
    }
    pub fn configuration_phase(&self) -> ExchangePhase {
        self.inner.configuration_phase()
    }
    pub fn configuration_plan_mode(&self) -> ConfigurationPlanMode {
        self.inner.core.configuration_plan_mode
    }
    pub fn compression_threshold(&self) -> Option<usize> {
        self.inner.core.compression_threshold
    }
    pub fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
    pub fn close(&mut self) {
        self.inner.close();
    }
    pub fn poll(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        if !self.inner.core.shutdown.is_empty() && !self.inner.core.shutdown_done {
            return Err(DiagnosticError::ShutdownInProgress);
        }
        self.inner.poll()
    }
    pub fn tick(&mut self) -> Result<bool, DiagnosticError> {
        if !self.inner.core.shutdown.is_empty() && !self.inner.core.shutdown_done {
            return Err(DiagnosticError::ShutdownInProgress);
        }
        self.inner.tick()
    }
}
impl<T: BoundedTransport> BoundedConnection<T> {
    /// Drop the transport before detaching. The returned model and all
    /// surviving host output remain private and cannot be retired here.
    pub fn detach_closed(mut self) -> FrozenClosedHost {
        self.close();
        let diagnostics = self.diagnostics();
        let observation = self.observation();
        let BoundedConnection { inner } = self;
        let DiagnosticConnection {
            core,
            bootstrap,
            staged_packet,
        } = inner;
        let ConnectionCore {
            terminal_fence,
            configuration,
            configuration_plan,
            digest_plan,
            control,
            input,
            output,
            offset,
            last_write_attempt,
            policy,
            deadline,
            play_work_deadline,
            rate,
            pre_probe_input_bytes,
            configuration_plan_mode,
            initial_player_input,
            initial_selected_slot,
            clock_origin,
            quiescing,
            quiesce_drained,
            polls,
            frames,
            bytes,
            play_started,
            actions,
            last_frame,
            budget,
            input_bytes_at_close,
            shutdown,
            shutdown_offset,
            shutdown_done,
            ..
        } = core;
        FrozenClosedHost {
            terminal_fence,
            bootstrap,
            configuration,
            configuration_plan,
            digest_plan,
            control,
            input,
            output,
            offset,
            staged_packet,
            attempt: last_write_attempt,
            shutdown,
            shutdown_offset,
            shutdown_done,
            diagnostics,
            observation,
            policy,
            deadline,
            play_work_deadline,
            rate,
            pre_probe_input_bytes,
            configuration_plan_mode,
            initial_player_input,
            initial_selected_slot,
            clock_origin,
            quiescing,
            quiesce_drained,
            polls,
            frames,
            bytes,
            play_started,
            actions,
            last_frame,
            budget,
            input_bytes_at_close,
        }
    }
    /// Consumes only a closed connection; refusal returns complete live custody.
    #[allow(clippy::result_large_err)]
    pub fn close_into_session_parts(
        mut self,
    ) -> Result<
        ironleaf_integration::fractional_survival::FractionalSessionParts,
        TerminalSessionFailure<T>,
    > {
        self.close();
        self.into_session_parts()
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
        if self.output_unsettled() {
            return Err(TerminalSessionFailure::Unsettled(self));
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
        if !self.is_closed() || self.output_unsettled() {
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
        if configuration_plan
            .as_ref()
            .is_some_and(|plan| plan.digest.is_some())
        {
            return Err(DiagnosticError::ConfigurationPlanUnavailable);
        }
        let now = Instant::now();
        let policy = bootstrap.policy();
        if deadline <= now || deadline.duration_since(now) > maximum_duration {
            return Err(DiagnosticError::InvalidDeadline);
        }
        if !configuration.is_initial_output_boundary()
            || bootstrap.retained_bootstrap() != bootstrap.initial_packet_count()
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
        let compression_threshold = configuration.compression_threshold();
        Ok(Self {
            bootstrap,
            staged_packet: None,
            core: ConnectionCore {
                policy,
                rate: None,
                pre_probe_input_bytes: 0,
                play_work_deadline: if policy.play_seconds().is_some() {
                    deadline - Duration::from_secs(policy.terminal_seconds())
                } else {
                    deadline
                },
                transport: Some(transport),
                terminal_fence: None,
                quiescing: false,
                quiesce_drained: false,
                control: crate::keepalive::KeepAlive::with_policy(policy)
                    .map_err(DiagnosticError::Control)?,
                clock_origin: now,
                control_clock_offset_ns: 0,
                #[cfg(test)]
                clock_override: None,
                configuration,
                configuration_plan,
                digest_plan: None,
                configuration_plan_mode,
                last_write_attempt: None,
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
                initial_selected_slot: None,
                actions: 0,
                last_frame: None,
                budget: None,
                input_bytes_at_close: None,
                shutdown: Vec::new(),
                shutdown_offset: 0,
                shutdown_done: false,
                compression_threshold,
                control_output: [0; 32],
                control_len: 0,
                control_offset: 0,
                control_raw_len: 0,
                control_raw_acked: 0,
            },
        })
    }
    pub fn network_input(&self, _bytes: &[u8]) -> Result<(), NetworkRefusal> {
        Err(NetworkRefusal::AuthenticationUnavailable)
    }
    pub fn bootstrap(&self) -> &CandidateBootstrap<A> {
        &self.bootstrap
    }
    pub fn configuration_phase(&self) -> ExchangePhase {
        self.core.configuration.phase()
    }
    pub fn configuration_plan_mode(&self) -> ConfigurationPlanMode {
        self.core.configuration_plan_mode
    }
    pub fn is_closed(&self) -> bool {
        self.core.transport.is_none()
    }
    pub fn close(&mut self) {
        if self.core.transport.is_some() {
            self.core.input_bytes_at_close = Some(self.core.input.len());
        }
        if self.core.terminal_fence.is_none() {
            let now = self.core.control_now();
            self.core.control.close(now);
            self.core.input.clear();
            self.core.output.clear();
            self.core.offset = 0;
            self.core.control_len = 0;
            self.core.control_offset = 0;
            self.core.control_raw_len = 0;
            self.core.control_raw_acked = 0;
            self.staged_packet = None;
        }
        // A fenced driver freezes control/input/output instead of aborting it.
        self.core.transport.take();
    }
    fn control_now(&self) -> u64 {
        self.core.control_now()
    }
    fn stage_output(&mut self) -> Result<(), DiagnosticError> {
        self.stage_output_limited(OUTPUT)
    }
    fn stage_output_limited(&mut self, maximum: usize) -> Result<(), DiagnosticError> {
        if self.core.configuration.phase() != ExchangePhase::CandidateComplete
            || !self.core.output.is_empty()
            || self.core.control.output().is_some()
        {
            return Ok(());
        }
        // Finish the physics portion of an ALREADY reserved server interval
        // after its complete resource/health output has drained, before reading
        // or dispatching any later peer action. This mints no scheduler credit.
        // Correction ACK remains gated by the original pending-teleport path.
        if self.bootstrap.gameplay().tick_pending()
            && self.bootstrap.gameplay().pending_teleport().is_none()
            && self.staged_packet.is_none()
            && self.bootstrap.queued_bootstrap() == 0
            && self.bootstrap.gameplay().queued_outputs() == 0
        {
            self.bootstrap
                .continue_tick()
                .map_err(DiagnosticError::Bootstrap)?;
        }
        if self.staged_packet.is_none() {
            self.staged_packet = self.bootstrap.pop_output();
        }
        if let Some(packet) = self.staged_packet.as_ref() {
            if let Some(threshold) = self.core.compression_threshold {
                let framed = encode_compressed(
                    packet.id(),
                    packet.as_bytes(),
                    threshold,
                    FrameLimits {
                        maximum_body_bytes: maximum,
                        maximum_length_prefix_bytes: 5,
                    },
                )
                .map_err(|error| match error {
                    WireError::LimitExceeded => {
                        self.core.budget = Some(DiagnosticBudget::OutputBuffer);
                        DiagnosticError::Budget
                    }
                    other => DiagnosticError::Frame(other),
                })?;
                if framed.len() > maximum {
                    self.core.budget = Some(DiagnosticBudget::OutputBuffer);
                    return Err(DiagnosticError::Budget);
                }
                self.core.output.extend_from_slice(&framed);
                self.staged_packet = None;
            } else {
                let (id, id_len) = encode_varint(packet.id());
                let body = packet
                    .as_bytes()
                    .len()
                    .checked_add(id_len)
                    .ok_or(DiagnosticError::Budget)?;
                let signed = i32::try_from(body).map_err(|_| DiagnosticError::Budget)?;
                let (prefix, prefix_len) = encode_varint(signed);
                if body + prefix_len > maximum {
                    self.core.budget = Some(DiagnosticBudget::OutputBuffer);
                    return Err(DiagnosticError::Budget);
                }
                self.core.output.extend_from_slice(&prefix[..prefix_len]);
                self.core.output.extend_from_slice(&id[..id_len]);
                self.core.output.extend_from_slice(packet.as_bytes());
                self.staged_packet = None;
            }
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
        self.core.active_deadline()
    }
    fn poll_inner(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        self.core.begin_poll()?;
        let ready = !self.core.quiescing
            && self.core.play_started
            && self.bootstrap.ready_for_actions()
            && self.staged_packet.is_none()
            && self.bootstrap.queued_bootstrap() == 0
            && self.bootstrap.gameplay().queued_outputs() == 0
            && self.core.output.is_empty()
            && (self.core.input.is_empty() || self.core.policy.play_seconds().is_some());
        self.core.poll_control(ready)?;
        if self.core.configuration.phase() != ExchangePhase::CandidateComplete {
            return self
                .core
                .poll_configuration(self.bootstrap.queued_bootstrap() != 0);
        }
        let (retained_configuration, classified) = self
            .core
            .configuration_before_output(self.bootstrap.queued_bootstrap() != 0)?;
        if classified {
            return Ok(DiagnosticProgress::Input);
        }
        // Drain input already read with the preceding ACK before exposing
        // another chunk group. In particular, a second coalesced ACK cannot
        // acknowledge a group whose finish frame has yet to be written.
        if self.core.input.is_empty()
            && self.core.output.is_empty()
            && self.staged_packet.is_none()
            && !self.core.quiescing
        {
            self.bootstrap.release_next_loading_group();
            if self.core.play_started
                && self.bootstrap.batch_received()
                && self.bootstrap.queued_bootstrap() == 0
                && self.bootstrap.gameplay().queued_outputs() == 0
            {
                self.bootstrap
                    .release_next_streaming_packets()
                    .map_err(DiagnosticError::Bootstrap)?;
            }
        }
        self.stage_output()?;
        // A fragmented retained configuration frame must complete in its
        // original phase. Holding output here prevents an early progress ACK
        // from becoming valid merely because its last bytes arrived later.
        if let Some(progress) = self.core.write_once(retained_configuration)? {
            return Ok(progress);
        }
        if self.core.quiescing {
            self.core.quiesce_drained = true;
            return Ok(DiagnosticProgress::Quiesced);
        }
        if self.dispatch()? {
            return Ok(DiagnosticProgress::Input);
        }
        match self.core.read_once()? {
            ReadResult::Pending => Ok(DiagnosticProgress::Pending),
            ReadResult::Eof => Err(DiagnosticError::Eof),
            ReadResult::Bytes(_) => {
                if self.dispatch()? {
                    Ok(DiagnosticProgress::Input)
                } else {
                    Ok(DiagnosticProgress::Pending)
                }
            }
        }
    }

    fn dispatch(&mut self) -> Result<bool, DiagnosticError> {
        if self.core.configuration.phase() != ExchangePhase::CandidateComplete {
            return self
                .core
                .dispatch_configuration(self.bootstrap.queued_bootstrap() != 0);
        }
        let consumed = {
            if self.bootstrap.ready_for_actions()
                && self.staged_packet.is_none()
                && self.bootstrap.queued_bootstrap() == 0
                && self.bootstrap.gameplay().queued_outputs() == 0
            {
                self.enter_play()?;
            }
            let inbound_limits = FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            };
            let mut owned_payload: Option<Vec<u8>> = None;
            let (packet_id, packet_consumed, borrowed_payload) =
                match self.core.compression_threshold {
                    None => {
                        let Some(parsed) = decode_uncompressed(&self.core.input, inbound_limits)
                            .map_err(DiagnosticError::Frame)?
                        else {
                            return Ok(false);
                        };
                        (parsed.id, parsed.consumed, Some(parsed.payload))
                    }
                    Some(threshold) => {
                        let Some(parsed) =
                            decode_compressed(&self.core.input, threshold, inbound_limits)
                                .map_err(DiagnosticError::Frame)?
                        else {
                            return Ok(false);
                        };
                        match parsed.payload {
                            std::borrow::Cow::Borrowed(slice) => {
                                (parsed.id, parsed.consumed, Some(slice))
                            }
                            std::borrow::Cow::Owned(vec) => {
                                owned_payload = Some(vec);
                                (parsed.id, parsed.consumed, None)
                            }
                        }
                    }
                };
            let packet = ironleaf_wire::frame::Packet {
                id: packet_id,
                payload: match (borrowed_payload, owned_payload.as_deref()) {
                    (Some(slice), _) => slice,
                    (None, Some(slice)) => slice,
                    (None, None) => &[],
                },
                consumed: packet_consumed,
            };
            self.core.last_frame = Some(InboundFrameMetadata {
                configuration: false,
                id: packet.id,
                payload_bytes: packet.payload.len(),
            });
            if self.core.play_started {
                if let Some(hooks) = &self.core.hooks {
                    if self.core.actions >= self.core.policy.envelopes() {
                        self.core.budget = Some(DiagnosticBudget::PlayEnvelopes);
                        return Err(DiagnosticError::Budget);
                    }
                    if self.core.policy.play_seconds().is_some()
                        && self.core.policy.io_bytes() - self.core.bytes < 4096
                    {
                        self.core.budget = Some(DiagnosticBudget::Bytes);
                        return Err(DiagnosticError::Budget);
                    }
                    let now = self.control_now();
                    if self.core.rate.as_mut().is_some_and(|rate| !rate.admit(now)) {
                        self.core.budget = Some(DiagnosticBudget::FrameRate);
                        return Err(DiagnosticError::Budget);
                    }
                    self.core.actions += 1;
                    (hooks.before_action)(
                        self.core
                            .transport
                            .as_mut()
                            .ok_or(DiagnosticError::Closed)?,
                    )
                    .map_err(|_| {
                        self.core.budget = Some(DiagnosticBudget::SessionEnvelopeRefused);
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
                if self.core.play_started {
                    self.bootstrap
                        .trusted_ground_input(input.flags)
                        .map_err(DiagnosticError::Bootstrap)?;
                } else {
                    // Retain one latest advisory state until all original
                    // loading/output/position-ACK gates admit Play. No tick,
                    // physics, loading progress or identity follows from it.
                    self.core.initial_player_input = Some(input.flags);
                }
            } else if packet.id == 0x36 {
                let ironleaf_java::gameplay::ServerboundGameplay::SelectedSlot(slot) =
                    ironleaf_java::gameplay::decode_serverbound(
                        packet.id,
                        packet.payload,
                        ironleaf_java::gameplay::GameplayLimits {
                            maximum_payload_bytes: 2,
                        },
                    )
                    .map_err(|error| {
                        DiagnosticError::Bootstrap(BootstrapError::Gameplay(
                            crate::gameplay_slice::GameplaySliceError::Gameplay(error),
                        ))
                    })?
                else {
                    return Err(DiagnosticError::Bootstrap(BootstrapError::Mapping));
                };
                let selected = u8::try_from(slot).map_err(|_| {
                    DiagnosticError::Bootstrap(BootstrapError::Gameplay(
                        crate::gameplay_slice::GameplaySliceError::Gameplay(
                            ironleaf_java::gameplay::GameplayError::InvalidSlot(slot),
                        ),
                    ))
                })?;
                if !self.core.play_started {
                    self.core.initial_selected_slot = Some(selected);
                } else if !self.bootstrap.ready_for_actions() {
                    self.bootstrap
                        .trusted_selected_slot(selected)
                        .map_err(DiagnosticError::Bootstrap)?;
                } else {
                    self.bootstrap
                        .trusted_payload(packet.id, packet.payload)
                        .map_err(DiagnosticError::Bootstrap)?;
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
                    if self.core.play_started {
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
                        let flags = self.core.initial_player_input.get_or_insert(current);
                        *flags = (*flags & !64) | if active { 64 } else { 0 };
                    }
                }
            } else if matches!(
                packet.id,
                ironleaf_java::play_controls::ATTACK_ID
                    | ironleaf_java::play_controls::CHAT_ACK_ID
                    | ironleaf_java::play_controls::CHAT_COMMAND_ID
                    | ironleaf_java::play_controls::CHAT_COMMAND_SIGNED_ID
                    | ironleaf_java::play_controls::CHAT_ID
                    | ironleaf_java::play_controls::PICK_ITEM_FROM_BLOCK_ID
                    | ironleaf_java::play_controls::PICK_ITEM_FROM_ENTITY_ID
                    | ironleaf_java::play_controls::PLACE_RECIPE_ID
                    | ironleaf_java::play_controls::RECIPE_BOOK_SEEN_RECIPE_ID
            ) {
                // Bounded-validate and discard standard harmless Play packets
                // while preserving normal frame and post-ready envelope charges.
                ironleaf_java::play_controls::discard_notification(packet.id, packet.payload)
                    .map_err(DiagnosticError::PlayControl)?;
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
                if self.core.pre_probe_input_bytes != 0 {
                    return Err(DiagnosticError::EarlyControl);
                }
                let now = self.core.control_now();
                self.core
                    .control
                    .accept(packet.payload, now)
                    .map_err(DiagnosticError::Control)?;
            } else {
                if self.core.play_started
                    && !self.bootstrap.ready_for_actions()
                    && packet.id == self.bootstrap.close_packet_id()
                {
                    self.bootstrap.trusted_correction_close(packet.payload)
                } else if self.core.play_started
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
            if self.core.input.len() > n
                && self.core.configuration.phase() == ExchangePhase::CandidateComplete
                && self.bootstrap.queued_bootstrap() != 0
            {
                return Err(DiagnosticError::EarlyInput);
            }
            self.core.pre_probe_input_bytes = self.core.pre_probe_input_bytes.saturating_sub(n);
            self.core.input.drain(..n);
            self.core.frames += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn enter_play(&mut self) -> Result<(), DiagnosticError> {
        if !self.core.play_started {
            if let Some(hooks) = &self.core.hooks {
                (hooks.begin_play)(
                    self.core
                        .transport
                        .as_mut()
                        .ok_or(DiagnosticError::Closed)?,
                )
                .map_err(|_| DiagnosticError::Transport)?;
                if Instant::now() >= self.active_deadline() {
                    return Err(DiagnosticError::Expired);
                }
            }
            if let Some(play_seconds) = self.core.policy.play_seconds() {
                if Instant::now() >= self.active_deadline() {
                    return Err(DiagnosticError::Expired);
                }
                self.core.play_work_deadline = self
                    .core
                    .play_work_deadline
                    .min(Instant::now() + Duration::from_secs(play_seconds));
                self.core.rate = Some(FrameRate::new(self.control_now()));
            }
            if let Some(flags) = self.core.initial_player_input.take() {
                self.bootstrap
                    .trusted_ground_input(flags)
                    .map_err(DiagnosticError::Bootstrap)?;
            }
            if let Some(slot) = self.core.initial_selected_slot.take() {
                self.bootstrap
                    .trusted_selected_slot(slot)
                    .map_err(DiagnosticError::Bootstrap)?;
            }
            self.core.play_started = true;
            let now = self.core.control_now();
            self.core.control.begin(now);
        }
        Ok(())
    }
    /// Explicit original tick after all retained connection output has drained.
    pub fn tick(&mut self) -> Result<bool, DiagnosticError> {
        if self.core.quiescing {
            return Err(DiagnosticError::Quiescing);
        }
        if self.is_closed() {
            return Err(DiagnosticError::Closed);
        }
        if Instant::now() >= self.active_deadline() {
            self.close();
            return Err(DiagnosticError::Expired);
        }
        if self.core.configuration.phase() != ExchangePhase::CandidateComplete
            || self.staged_packet.is_some()
            || !self.core.output.is_empty()
            || self.core.control.output().is_some()
        {
            return Err(DiagnosticError::Bootstrap(BootstrapError::OutputPending));
        }
        if self.core.polls >= self.core.policy.polls() {
            self.core.budget = Some(DiagnosticBudget::Polls);
            self.close();
            return Err(DiagnosticError::Budget);
        }
        self.core.polls += 1;
        if self.bootstrap.ready_for_actions()
            && self.staged_packet.is_none()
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

#[cfg(any(test, feature = "shared-play"))]
#[path = "shared_loading_transfer.rs"]
mod shared_loading_transfer;
#[cfg(any(test, feature = "shared-play"))]
pub use shared_loading_transfer::{
    ClosedSharedTransfer, CompletedSharedLoading, FrozenCompletedSharedLoading,
    FrozenSharedLoading, ReceiptHandoffError, SharedCloseError, SharedCloseFailure, SharedLoading,
    SharedLoadingLimits, SharedLoadingStartFailure, SharedOutputQueueError,
    SharedTransportShutdown,
};

#[cfg(test)]
#[path = "railway60_tests.rs"]
mod railway60_tests;

#[cfg(test)]
#[path = "configuration_only_core_tests.rs"]
pub(crate) mod configuration_only_core_tests;

#[cfg(all(test, unix))]
#[path = "shared_actual_transfer_tests.rs"]
mod shared_actual_transfer_tests;

#[cfg(test)]
mod carrier_tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};
    struct CountingTransport(Rc<Cell<usize>>);
    impl Drop for CountingTransport {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    impl CandidateTransport for CountingTransport {
        fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
            Ok(ReadResult::Pending)
        }
        fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
            Ok(WriteResult::Pending)
        }
    }
    impl BoundedTransport for CountingTransport {
        fn begin_play(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
        fn before_action(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
    }
    fn carrier() -> Result<PreAuthCarrier<Rc<Cell<usize>>, CountingTransport>, String> {
        PreAuthCarrier::try_reserve(64 * 1024).map_err(|e| format!("{e:?}"))
    }
    #[test]
    fn staging_place_is_unavailable_in_host_mode_before_incoming_custody_moves()
    -> Result<(), String> {
        let mut owner = carrier()?;
        let identity = Rc::new(Cell::new(7));
        let incoming = identity.clone();
        assert!(owner.staging_place().is_some());
        let vacant = owner.into_host().map_err(|_| "host transition refused")?;
        let mut host = vacant.carrier;
        let pointer = host.cells.as_ptr();
        assert!(host.staging_place().is_none());
        assert!(host.staging_place().is_none());
        assert!(Rc::ptr_eq(&incoming, &identity));
        assert_eq!(host.cells.as_ptr(), pointer);
        Ok(())
    }
    #[test]
    fn occupied_stage_and_nonstage_conversion_preserve_exact_allocation_and_value()
    -> Result<(), String> {
        let mut owner = carrier()?;
        let pointer = owner.cells.as_ptr();
        let bytes = owner.reserved_bytes();
        let first = Rc::new(Cell::new(3));
        let second = Rc::new(Cell::new(5));
        owner
            .insert_stage(first.clone())
            .map_err(|_| "first insert")?;
        let refused = owner
            .insert_stage(second.clone())
            .err()
            .ok_or("occupied insert accepted")?;
        assert!(Rc::ptr_eq(&refused, &second));
        let mut owner = owner
            .into_host()
            .err()
            .ok_or("occupied conversion accepted")?;
        assert_eq!(pointer, owner.cells.as_ptr());
        assert!(Rc::ptr_eq(owner.stage().ok_or("lost first")?, &first));
        assert!(Rc::ptr_eq(
            &owner.take_stage().ok_or("missing first")?,
            &first
        ));
        assert!(owner.take_stage().is_none());
        let vacant = owner.into_host().map_err(|_| "empty conversion refused")?;
        assert_eq!(pointer, vacant.carrier.cells.as_ptr());
        assert_eq!(bytes, vacant.carrier.reserved_bytes());
        // Even a private malformed repeated conversion must return its storage.
        let owner = vacant
            .carrier
            .into_host()
            .err()
            .ok_or("duplicate conversion accepted")?;
        assert_eq!(pointer, owner.cells.as_ptr());
        assert!(PreAuthCarrier::<u8, CountingTransport>::try_reserve(0).is_err());
        Ok(())
    }
    #[test]
    fn refusal_retains_partial_buffers_and_transport_until_matching_local_stop()
    -> Result<(), String> {
        let drops = Rc::new(Cell::new(0));
        let owner = carrier()?;
        let pointer = owner.cells.as_ptr();
        let (fence, resolver) = host_terminal_pair();
        let mut filled = owner
            .into_host()
            .map_err(|_| "conversion")?
            .fill(FencedCoreInputs {
                transport: CountingTransport(drops.clone()),
                configuration: configuration_only_core_tests::exchange()?,
                policy: SessionPolicy::Diagnostic,
                deadline: Instant::now() + Duration::from_secs(10),
                tail: RetainedLoginTail::new([7; 4096], 9, 2),
                plan: None,
                fence,
            });
        let input_pointer;
        let input_capacity;
        if let PreAuthCell::Host {
            build: Some(state), ..
        } = &mut filled.carrier.cells[0]
        {
            // A legitimate partial build owner; no allocator-failure simulation is claimed.
            state
                .input
                .try_reserve_exact(16)
                .map_err(|e| e.to_string())?;
            state.input.extend_from_slice(&[2, 3]);
            input_pointer = state.input.as_ptr();
            input_capacity = state.input.capacity();
        } else {
            return Err("missing build".into());
        }
        let mut failure = filled.prepare().err().ok_or("invalid tail accepted")?;
        assert!(matches!(failure.error(), DiagnosticError::Budget));
        assert_eq!(pointer, failure.carrier.cells.as_ptr());
        match &failure.carrier.cells[0] {
            PreAuthCell::Host {
                build: Some(state),
                core: None,
            } => {
                assert_eq!(state.input.as_ptr(), input_pointer);
                assert_eq!(state.input.capacity(), input_capacity);
                assert_eq!(state.input, [2, 3]);
            }
            _ => return Err("lost partial buffers".into()),
        }
        assert_eq!(drops.get(), 0);
        assert!(failure.stop_local(&resolver));
        assert!(!failure.stop_local(&resolver));
        assert!(matches!(failure.error(), DiagnosticError::Budget));
        assert_eq!(drops.get(), 1);
        Ok(())
    }
    #[test]
    fn same_allocation_survives_core_freeze_and_build_refusal_with_exact_fence_and_drop()
    -> Result<(), String> {
        for valid in [false, true] {
            let drops = Rc::new(Cell::new(0));
            let owner = carrier()?;
            let pointer = owner.cells.as_ptr();
            let bytes = owner.reserved_bytes();
            let (fence, resolver) = host_terminal_pair();
            let (_, wrong) = host_terminal_pair();
            let filled = owner
                .into_host()
                .map_err(|_| "host conversion")?
                .fill(FencedCoreInputs {
                    transport: CountingTransport(drops.clone()),
                    configuration: configuration_only_core_tests::exchange()?,
                    policy: SessionPolicy::Diagnostic,
                    deadline: Instant::now() + Duration::from_secs(10),
                    tail: RetainedLoginTail::new([5; 4096], 4, 7),
                    plan: if valid {
                        Some(
                            GuardedConfigurationPlan::new(vec![], vec![])
                                .map_err(|e| format!("{e:?}"))?,
                        )
                    } else {
                        None
                    },
                    fence,
                });
            match filled.prepare() {
                Ok(mut core) => {
                    assert!(valid);
                    assert_eq!(pointer, core.carrier.cells.as_ptr());
                    assert_eq!(bytes, core.carrier.reserved_bytes());
                    assert_eq!(core.core().input, [5, 5, 5]);
                    assert!(core.matches_terminal_resolver(&resolver));
                    assert!(!core.matches_terminal_resolver(&wrong));
                    assert_eq!(drops.get(), 0);
                    core.stop_local();
                    core.stop_local();
                    assert_eq!(drops.get(), 1);
                    let frozen = core.freeze();
                    assert_eq!(pointer, frozen.carrier.cells.as_ptr());
                    assert_eq!(bytes, frozen.carrier.reserved_bytes());
                    assert!(frozen.matches_terminal_resolver(&resolver));
                    assert!(!frozen.matches_terminal_resolver(&wrong));
                    drop(frozen);
                }
                Err(mut failure) => {
                    assert!(!valid);
                    assert!(matches!(
                        failure.error(),
                        DiagnosticError::ConfigurationPlanUnavailable
                    ));
                    assert_eq!(pointer, failure.carrier.cells.as_ptr());
                    assert_eq!(bytes, failure.carrier.reserved_bytes());
                    assert!(failure.matches_terminal_resolver(&resolver));
                    assert!(!failure.stop_local(&wrong));
                    assert_eq!(drops.get(), 0);
                    assert!(failure.stop_local(&resolver));
                    assert!(!failure.stop_local(&resolver));
                    assert_eq!(drops.get(), 1);
                    assert!(matches!(
                        failure.error(),
                        DiagnosticError::ConfigurationPlanUnavailable
                    ));
                    match &failure.carrier.cells[0] {
                        PreAuthCell::Host {
                            build: Some(state),
                            core: None,
                        } => assert_eq!(state.tail.slice(), Some(&[5, 5, 5][..])),
                        _ => return Err("lost failed build or destination".into()),
                    }
                    drop(failure);
                }
            }
            assert_eq!(drops.get(), 1);
        }
        Ok(())
    }
}

#[cfg(test)]
mod compressed_session_tests {
    use super::*;
    use crate::{candidate_bootstrap::*, gameplay_slice::*, slice::SliceHost};
    use ironleaf_integration::{
        flat_initialization::FlatContext,
        section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
        survival_slice::initialize_survival_slice,
    };
    use ironleaf_java::{
        configuration::ConfigurationLimits,
        configuration_exchange::{ConfigurationExchange, ExchangeLimits},
        configuration_frame::CandidateConfigurationPayload,
        configuration_nested::{self, NestedLimits},
        gameplay::GameplayLimits,
        gameplay_inventory::InventoryLimits,
    };
    use ironleaf_model::{BlockState, ChunkPos};
    use ironleaf_nbt::NbtLimits;
    use ironleaf_sim::inventory::ItemId;
    use ironleaf_wire::frame::{FrameLimits, decode_compressed, encode_compressed};
    use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    fn show(e: impl core::fmt::Debug) -> String {
        format!("{e:?}")
    }

    struct Script {
        input: VecDeque<Vec<u8>>,
        writes: Rc<RefCell<Vec<u8>>>,
        shutdown_writes: Rc<RefCell<Vec<u8>>>,
        write_cap: usize,
    }

    impl CandidateTransport for Script {
        fn read(&mut self, dst: &mut [u8]) -> Result<ReadResult, TransportFault> {
            let Some(mut front) = self.input.pop_front() else {
                return Ok(ReadResult::Pending);
            };
            let n = dst.len().min(front.len());
            dst[..n].copy_from_slice(&front[..n]);
            front.drain(..n);
            if !front.is_empty() {
                self.input.push_front(front);
            }
            Ok(ReadResult::Bytes(n))
        }
        fn write(&mut self, src: &[u8]) -> Result<WriteResult, TransportFault> {
            let n = src.len().min(self.write_cap);
            self.writes.borrow_mut().extend_from_slice(&src[..n]);
            Ok(WriteResult::Bytes(n))
        }
    }

    impl BoundedTransport for Script {
        fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
            Ok(())
        }
        fn write_shutdown(&mut self, src: &[u8]) -> Result<WriteResult, TransportFault> {
            self.shutdown_writes.borrow_mut().extend_from_slice(src);
            Ok(WriteResult::Bytes(src.len()))
        }
        fn begin_play(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
        fn before_action(&mut self) -> Result<(), TransportFault> {
            Ok(())
        }
    }

    #[test]
    fn compressed_configuration_play_keepalive_and_shutdown_roundtrip() -> Result<(), String> {
        let context = FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        };
        let map = StateRegistryMap::new(
            &[
                StateMapping {
                    state: BlockState(2),
                    external_id: 0,
                },
                StateMapping {
                    state: BlockState(9),
                    external_id: 1,
                },
            ],
            MapLimits { maximum_entries: 2 },
        )
        .map_err(show)?;
        let pair = initialize_survival_slice(
            FlatSpec {
                position: ChunkPos { x: 0, z: 0 },
                base_y: 0,
                height: 1,
                default_state: BlockState(2),
                fill_state: BlockState(9),
            },
            context,
            &map,
            ItemId(23),
            FlatLimits {
                maximum_cells: 256,
                maximum_entries: 264,
            },
            &mut FlatCredits {
                cells: 256,
                entries: 256,
            },
        )
        .map_err(show)?;
        let host = SliceHost::new(pair, context, BlockState(9), ItemId(23))
            .map_err(show)?
            .with_policy(SessionPolicy::Railway60)
            .map_err(show)?;
        let mapping = GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 0,
            fill_id: 1,
            item: ItemId(23),
            item_id: 1,
        };
        let bootstrap = CandidateBootstrap::new(
            host,
            mapping,
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 63,
            },
            BootstrapLimits {
                maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
                chunk: crate::candidate_chunk::CandidateChunkLimits {
                    maximum_output_bytes: 131_072,
                    maximum_cells: 98_304,
                    maximum_comparisons: 196_608,
                },
                gameplay: GameplaySliceLimits {
                    gameplay: GameplayLimits {
                        maximum_payload_bytes: 64,
                    },
                    inventory: InventoryLimits {
                        maximum_payload_bytes: 512,
                    },
                },
            },
            &mut ProjectionCredits {
                cells: 98_304,
                comparisons: 196_608,
            },
        )
        .map_err(show)?;

        let ex_limits = ExchangeLimits {
            frame: FrameLimits {
                maximum_body_bytes: 2048,
                maximum_length_prefix_bytes: 3,
            },
            simple: ConfigurationLimits {
                maximum_payload_bytes: 1024,
                maximum_rest_bytes: 1024,
                maximum_cookie_bytes: 512,
                maximum_list_entries: 64,
            },
            nested: NestedLimits {
                maximum_payload_bytes: 1024,
                maximum_entries: 64,
                maximum_text_bytes: 512,
                maximum_nbt_bytes: 512,
                maximum_nbt_nodes: 64,
                maximum_work_units: 100_000,
                nbt: NbtLimits {
                    maximum_bytes: 512,
                    maximum_depth: 8,
                    maximum_tags: 64,
                    maximum_collection_length: 64,
                    maximum_string_bytes: 256,
                },
            },
            maximum_plan_frames: 32,
            maximum_queued_bytes: 4096,
            maximum_inbound_frames: 64,
            maximum_validation_work: 1_048_576,
        };
        let packet = configuration_nested::decode_clientbound(
            7,
            &[1, b'r', 1, 1, b'a', 1, 10, 0],
            ex_limits.nested,
        )
        .map_err(show)?;
        let configuration =
            ConfigurationExchange::new(&[CandidateConfigurationPayload::Nested(packet)], ex_limits)
                .map_err(show)?
                .with_compression_threshold(256)
                .map_err(show)?;

        let frame_limits = FrameLimits {
            maximum_body_bytes: 262_144,
            maximum_length_prefix_bytes: 5,
        };
        let mut play_in =
            encode_compressed(0x0b, &1_f32.to_be_bytes(), 256, frame_limits).map_err(show)?;
        play_in.extend(encode_compressed(0x2c, &[], 256, frame_limits).map_err(show)?);
        let tp_ack = ironleaf_java::teleport::encode_accept(
            ironleaf_java::teleport::TeleportAccept {
                id: 1,
                position: [8.0, 1.0, 8.0],
                yaw: 0.0,
                pitch: 0.0,
            },
            ironleaf_java::teleport::TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        play_in.extend(encode_compressed(0, tp_ack.as_bytes(), 256, frame_limits).map_err(show)?);

        let writes = Rc::new(RefCell::new(Vec::new()));
        let shutdown_writes = Rc::new(RefCell::new(Vec::new()));
        let transport = Script {
            input: vec![
                encode_compressed(7, &[0], 256, frame_limits).map_err(show)?,
                encode_compressed(3, &[], 256, frame_limits).map_err(show)?,
                play_in,
            ]
            .into(),
            writes: writes.clone(),
            shutdown_writes: shutdown_writes.clone(),
            write_cap: 7, // force partial writes including compressed KeepAlive
        };
        let deadline = Instant::now() + Duration::from_secs(78);
        let mut conn =
            BoundedConnection::new_bounded(transport, configuration, bootstrap, deadline)
                .map_err(show)?;
        assert_eq!(conn.compression_threshold(), Some(256));
        conn.inner.core.clock_override = Some(0);

        for _ in 0..4000 {
            conn.poll().map_err(show)?;
            if conn.observation().play_started {
                break;
            }
        }
        assert!(conn.observation().play_started);

        // Trigger a KeepAlive and drain it in partial 7-byte writes, then reply compressed.
        conn.inner.core.clock_override = Some(crate::keepalive::FIRST_NS + 1);
        for _ in 0..64 {
            conn.poll().map_err(show)?;
            if conn.observation().keepalives_issued == 1
                && conn.observation().pending_output_bytes == 0
            {
                break;
            }
        }
        assert_eq!(conn.observation().keepalives_issued, 1);
        assert_eq!(conn.observation().pending_output_bytes, 0);

        let ka_reply =
            encode_compressed(0x1c, &1_i64.to_be_bytes(), 256, frame_limits).map_err(show)?;
        conn.inner
            .core
            .transport
            .as_mut()
            .ok_or("missing transport")?
            .input
            .push_back(ka_reply);
        for _ in 0..16 {
            conn.poll().map_err(show)?;
            if conn.observation().keepalives_accepted == 1 {
                break;
            }
        }
        assert_eq!(conn.observation().keepalives_accepted, 1);

        // Verify ALL server-sent frames on the wire decode cleanly under compressed framing!
        let wire_bytes = writes.borrow();
        let mut offset = 0_usize;
        let mut ids = Vec::new();
        while offset < wire_bytes.len() {
            let pkt = decode_compressed(&wire_bytes[offset..], 256, frame_limits)
                .map_err(show)?
                .ok_or("truncated compressed outbound frame")?;
            ids.push(pkt.id);
            offset += pkt.consumed;
        }
        assert_eq!(offset, wire_bytes.len());
        assert!(ids.contains(&0x2e)); // chunk packet decoded via compressed framing!
        assert!(ids.contains(&0x2d)); // KeepAlive packet decoded via compressed framing!

        // Quiesce and send compressed shutdown frame.
        loop {
            if matches!(
                conn.poll_quiesce().map_err(show)?,
                DiagnosticProgress::Quiesced
            ) {
                break;
            }
        }
        let shutdown = encode_compressed(0x20, b"\x04done", 256, frame_limits).map_err(show)?;
        assert!(conn.poll_shutdown_frame(&shutdown).map_err(show)?);
        assert_eq!(&*shutdown_writes.borrow(), &shutdown);
        Ok(())
    }
}
