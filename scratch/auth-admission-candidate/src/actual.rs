//! Actual opaque native owner + actual sealed service path, never mock providers.
use crate::socket::SocketError;
use crate::{
    AdmissionCandidate, AdmissionError,
    intro::{HelloStep, Prelude, PreludeReady},
    listener_session::{ListenerSession, SessionIdentity, SessionLease, SessionRetirement},
    socket::{SocketCustody, SocketShutdown, SocketStep},
    state,
};
use ironleaf_attempt_budget_candidate::SessionBudget;
use ironleaf_attempt_budget_candidate::{AttemptBudget, BudgetError, Cancellation};
use ironleaf_auth_json_candidate::profile::{ProfileAction, ProfileProperty};
use ironleaf_cipher_cutover_candidate::NativeSessionCutover;
use ironleaf_cipher_cutover_candidate::{NativeCutover, SessionPlan};
use ironleaf_native_offline_candidate::{NativeLogin, NativeSessionNonce};
use ironleaf_session_service_candidate::SessionProfile;
use ironleaf_session_service_candidate::{AdmissionBlocked, ReleasedProfile, ServiceOwner};
use std::{net::TcpStream, sync::Arc, time::Instant};

fn state_error(error: state::StateError) -> AdmissionError {
    match error {
        state::StateError::InvalidDeadline => AdmissionError::Input,
        state::StateError::Expired => AdmissionError::Expired,
        state::StateError::Exhausted => AdmissionError::Exhausted,
        state::StateError::CryptoNotReady | state::StateError::AlreadyUsed => {
            AdmissionError::Refused
        }
    }
}
fn budget_error(error: BudgetError) -> AdmissionError {
    match error {
        BudgetError::Cancelled => AdmissionError::Cancelled,
        BudgetError::Deadline => AdmissionError::Expired,
        BudgetError::InvalidDeadline => AdmissionError::Input,
    }
}
struct Name {
    bytes: [u8; 48],
    length: usize,
}
impl Name {
    fn new(name: &str) -> Result<Self, AdmissionError> {
        if name.is_empty() || name.len() > 48 || name.encode_utf16().count() > 16 {
            return Err(AdmissionError::Input);
        }
        let mut result = Self {
            bytes: [0; 48],
            length: name.len(),
        };
        result.bytes[..name.len()].copy_from_slice(name.as_bytes());
        Ok(result)
    }
    fn text(&self) -> Result<&str, AdmissionError> {
        core::str::from_utf8(&self.bytes[..self.length]).map_err(|_| AdmissionError::Input)
    }
}
struct Hash {
    bytes: [u8; 41],
    length: usize,
}
impl Hash {
    // Sole constructor: material from this owner's actual successful native pair.
    fn from_cutover(cutover: &NativeCutover) -> Result<Self, AdmissionError> {
        let text = cutover
            .server_hash()
            .map_err(|_| AdmissionError::Cutover)?
            .ok_or(AdmissionError::Refused)?
            .as_str()
            .map_err(|_| AdmissionError::Cutover)?;
        if text.is_empty() || text.len() > 41 {
            return Err(AdmissionError::Cutover);
        }
        let mut result = Self {
            bytes: [0; 41],
            length: text.len(),
        };
        result.bytes[..text.len()].copy_from_slice(text.as_bytes());
        Ok(result)
    }
    fn text(&self) -> Result<&str, AdmissionError> {
        core::str::from_utf8(&self.bytes[..self.length]).map_err(|_| AdmissionError::Cutover)
    }
    fn matches(&self, cutover: &NativeCutover) -> Result<(), AdmissionError> {
        let current = Self::from_cutover(cutover)?;
        if self.bytes != current.bytes || self.length != current.length {
            return Err(AdmissionError::Mismatch);
        }
        Ok(())
    }
}

/// Owns one listener's bounded session nonce lifetime. Acquiring a physical
/// connection lease does not generate randomness. This metadata grants no
/// authentication/admission authority; active custody is thread-confined.
pub struct ListenerSessionOwner {
    session: ListenerSession<NativeSessionNonce>,
}
impl ListenerSessionOwner {
    pub fn new() -> Self {
        Self {
            session: ListenerSession::new(),
        }
    }
}
impl Default for ListenerSessionOwner {
    fn default() -> Self {
        Self::new()
    }
}
impl core::fmt::Debug for ListenerSessionOwner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ListenerSessionOwner { content: [redacted] }")
    }
}

/// Pending same-socket handshake/Login Hello custody. No caller name/UUID/bytes
/// can supply the private parsed identity claim. Native construction precedes
/// this owner and still requires the independent prelaunch watchdog.
/// Descriptor aliases created before handoff cannot be detected here.
pub struct PendingSocketLogin {
    socket: Option<SocketCustody>,
    login: Option<NativeLogin>,
    session: Option<SessionLease<NativeSessionNonce>>,
    prelude: Prelude,
    budget: AttemptBudget,
    cancellation: Cancellation,
    transferred: bool,
    plan: Option<SessionPlan>,
    buffers: Option<ironleaf_cipher_cutover_candidate::CipherBufferReservation>,
}
impl core::fmt::Debug for PendingSocketLogin {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("PendingSocketLogin { content: [redacted] }")
    }
}
/// Exact inputs and any acquired intermediate resources after setup refusal.
/// The error is observable; dropping this value is not a closure receipt.
#[must_use = "failed setup retains the original socket and login custody"]
pub struct RetainedPendingSetupFailure {
    error: AdmissionError,
    stream: Option<TcpStream>,
    socket: Option<SocketCustody>,
    login: Option<NativeLogin>,
    plan: Option<SessionPlan>,
    session: Option<SessionLease<NativeSessionNonce>>,
    budget: Option<AttemptBudget>,
    cancellation: Cancellation,
    released: bool,
}
impl RetainedPendingSetupFailure {
    pub fn error(&self) -> AdmissionError {
        self.error
    }
    /// Explicitly drop locally owned setup resources, as the original failed
    /// constructor did. This does not establish peer receipt or OS closure.
    pub fn release_local(&mut self) {
        self.socket = None;
        self.stream = None;
        self.login = None;
        self.plan = None;
        self.session = None;
        self.budget = None;
        self.released = true;
    }
    pub fn is_released_locally(&self) -> bool {
        self.released
    }
}
impl PendingSocketLogin {
    /// Construct using the actual stream/login/plan; on every ordinary setup
    /// refusal return the same inputs and any already-acquired resources.
    pub fn new_with_plan_retaining(
        stream: TcpStream,
        login: NativeLogin,
        plan: SessionPlan,
        cancellation: Cancellation,
        listener: &ListenerSessionOwner,
    ) -> Result<Self, RetainedPendingSetupFailure> {
        let buffers =
            match ironleaf_cipher_cutover_candidate::CipherBufferReservation::try_reserve(2 * 8192)
            {
                Ok(buffers) => buffers,
                Err(_) => {
                    return Err(RetainedPendingSetupFailure {
                        error: AdmissionError::Cutover,
                        stream: Some(stream),
                        socket: None,
                        login: Some(login),
                        plan: Some(plan),
                        session: None,
                        budget: None,
                        cancellation,
                        released: false,
                    });
                }
            };
        Self::new_with_plan_retaining_reserved(stream, login, plan, cancellation, listener, buffers)
    }
    pub fn new_with_plan_retaining_reserved(
        stream: TcpStream,
        login: NativeLogin,
        plan: SessionPlan,
        cancellation: Cancellation,
        listener: &ListenerSessionOwner,
        buffers: ironleaf_cipher_cutover_candidate::CipherBufferReservation,
    ) -> Result<Self, RetainedPendingSetupFailure> {
        let deadline = plan.auth_deadline();
        let mut held = RetainedPendingSetupFailure {
            error: AdmissionError::Refused,
            stream: Some(stream),
            socket: None,
            login: Some(login),
            plan: Some(plan),
            session: None,
            budget: None,
            cancellation,
            released: false,
        };
        let budget = match AttemptBudget::new(deadline, held.cancellation.clone()) {
            Ok(budget) => budget,
            Err(error) => {
                held.error = budget_error(error);
                return Err(held);
            }
        };
        if let Err(error) = budget.check() {
            held.error = budget_error(error);
            held.budget = Some(budget);
            return Err(held);
        }
        held.budget = Some(budget);
        held.session = match listener.session.acquire() {
            Ok(session) => Some(session),
            Err(_) => {
                held.error = AdmissionError::Exhausted;
                return Err(held);
            }
        };
        let Some(stream) = held.stream.take() else {
            return Err(held);
        };
        held.socket = match SocketCustody::new_retaining(stream) {
            Ok(socket) => Some(socket),
            Err((_, stream)) => {
                held.stream = Some(stream);
                held.error = AdmissionError::Socket;
                return Err(held);
            }
        };
        if let Some(budget) = held.budget.as_ref() {
            if let Err(error) = budget.check() {
                held.error = budget_error(error);
                return Err(held);
            }
        } else {
            return Err(held);
        }
        let parts = (
            held.socket.take(),
            held.login.take(),
            held.session.take(),
            held.budget.take(),
            held.plan.take(),
        );
        match parts {
            (Some(socket), Some(login), Some(session), Some(budget), Some(plan)) => Ok(Self {
                socket: Some(socket),
                login: Some(login),
                session: Some(session),
                prelude: Prelude::new(),
                budget,
                cancellation: held.cancellation,
                transferred: false,
                plan: Some(plan),
                buffers: Some(buffers),
            }),
            (socket, login, session, budget, plan) => {
                held.socket = socket;
                held.login = login;
                held.session = session;
                held.budget = budget;
                held.plan = plan;
                Err(held)
            }
        }
    }
    pub fn new(
        stream: TcpStream,
        login: NativeLogin,
        deadline: Instant,
        cancellation: Cancellation,
        listener: &ListenerSessionOwner,
    ) -> Result<Self, AdmissionError> {
        let buffers =
            ironleaf_cipher_cutover_candidate::CipherBufferReservation::try_reserve(2 * 8192)
                .map_err(|_| AdmissionError::Cutover)?;
        let budget = AttemptBudget::new(deadline, cancellation.clone()).map_err(budget_error)?;
        budget.check().map_err(budget_error)?;
        let session = listener
            .session
            .acquire()
            .map_err(|_| AdmissionError::Exhausted)?;
        let socket = SocketCustody::new(stream).map_err(|_| AdmissionError::Socket)?;
        budget.check().map_err(budget_error)?;
        Ok(Self {
            socket: Some(socket),
            login: Some(login),
            session: Some(session),
            prelude: Prelude::new(),
            budget,
            cancellation,
            transferred: false,
            plan: None,
            buffers: Some(buffers),
        })
    }
    /// Attach a predeclared finite cipher plan before KEY or any cipher update.
    /// The plan's original auth deadline bounds introduction and service work;
    /// its whole deadline grants no continuation or cleanup authority.
    pub fn new_with_plan(
        stream: TcpStream,
        login: NativeLogin,
        plan: SessionPlan,
        cancellation: Cancellation,
        listener: &ListenerSessionOwner,
    ) -> Result<Self, AdmissionError> {
        let mut pending = Self::new(stream, login, plan.auth_deadline(), cancellation, listener)?;
        pending.plan = Some(plan);
        Ok(pending)
    }
    fn close(&mut self) {
        self.cancellation.cancel();
        if let Some(socket) = self.socket.as_mut() {
            socket.close();
        }
        self.socket = None;
        self.login = None;
        self.session = None;
    }
    /// Closed fixture route only, never a caller-supplied address assertion.
    #[cfg(test)]
    pub(super) fn is_loopback(&self) -> Result<bool, AdmissionError> {
        self.budget.check().map_err(budget_error)?;
        let socket = self.socket.as_ref().ok_or(AdmissionError::Socket)?;
        Ok(socket.is_open() && socket.is_loopback())
    }
    /// At most one bounded read on the permanently owned socket. Once parsed,
    /// this stops reading and retains every coalesced trailing byte as raw tail.
    pub fn poll_hello(&mut self) -> Result<HelloStep, AdmissionError> {
        if let Err(error) = self.budget.check() {
            self.close();
            return Err(budget_error(error));
        }
        let result = match self.socket.as_mut() {
            Some(socket) => socket.read_prelude(&mut self.prelude, &self.budget),
            None => return Err(AdmissionError::Socket),
        };
        match result {
            Ok(step) => {
                if let Err(error) = self.budget.check() {
                    self.close();
                    return Err(budget_error(error));
                }
                Ok(step)
            }
            Err(_) => {
                self.close();
                Err(AdmissionError::Socket)
            }
        }
    }
    /// Consumes the pending owner; failure closes socket/native custody. No
    /// deadline reset, new socket or externally supplied name/tail is accepted.
    pub fn into_auth(mut self) -> Result<ConnectionAdmissionOwner, AdmissionError> {
        self.budget.check().map_err(budget_error)?;
        if !self.socket.as_ref().is_some_and(|socket| socket.is_open()) {
            return Err(AdmissionError::Socket);
        }
        let parsed = self
            .prelude
            .take_ready()
            .map_err(|_| AdmissionError::Input)?;
        let name = Name::new(parsed.name())?;
        let login = self.login.take().ok_or(AdmissionError::Refused)?;
        // Lazy first demand, after the same socket's Hello and before KEY can
        // consume/drop this login backend. Reuse the opaque cached listener
        // nonce while any physical lease lives; no new key/context is created.
        self.session
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .nonce(|| {
                login
                    .generate_session_nonce()
                    .map_err(|_| crate::listener_session::ListenerError::Source)
            })
            .map_err(|_| AdmissionError::Cutover)?;
        self.budget.check().map_err(budget_error)?;
        let buffers = self.buffers.take().ok_or(AdmissionError::Cutover)?;
        let mut cutover = match self.plan.take() {
            Some(plan) => NativeCutover::new_with_plan_retaining_reserved(login, plan, buffers)
                .map_err(|(error, _, _)| error),
            None => NativeCutover::new_retaining_reserved(login, self.budget.deadline(), buffers)
                .map_err(|(error, _)| error),
        }
        .map_err(|_| AdmissionError::Cutover)?;
        if let Err(error) = self.budget.check() {
            cutover.transport_fault();
            return Err(budget_error(error));
        }
        if cutover.receive(parsed.tail()).is_err() {
            cutover.transport_fault();
            return Err(AdmissionError::Cutover);
        }
        if let Err(error) = self.budget.check() {
            cutover.transport_fault();
            return Err(budget_error(error));
        }
        let session = self.session.take().ok_or(AdmissionError::Refused)?;
        let Some(socket) = self.socket.take() else {
            cutover.transport_fault();
            return Err(AdmissionError::Socket);
        };
        // Every fallible operation completed while pending owned the socket.
        // Disarm only after construction; otherwise pending Drop cancels the
        // same token and would invalidate the successful transferred owner.
        let owner = ConnectionAdmissionOwner::from_prelude(
            socket,
            name,
            cutover,
            session,
            self.budget.clone(),
            self.cancellation.clone(),
        );
        self.transferred = true;
        Ok(owner)
    }
}
/// Caller-owned same-socket Hello-to-auth transition. Failures latch and
/// follow the original terminal close/cancel behavior. Already-dropped socket,
/// login or session resources are not claimed as retained; any surviving
/// cutover is closed before it remains here. Drop is not settlement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetainedAuthStatus {
    Active,
    TerminalClosed,
    Transferred,
}
#[must_use = "the authentication transition retains its current terminal state"]
pub struct RetainedAuthTransition {
    pending: PendingSocketLogin,
    parsed: Option<PreludeReady>,
    name: Option<Name>,
    login: Option<NativeLogin>,
    cutover: Option<NativeCutover>,
    failure: Option<AdmissionError>,
    complete: bool,
}
impl RetainedAuthTransition {
    pub fn new(pending: PendingSocketLogin) -> Self {
        Self {
            pending,
            parsed: None,
            name: None,
            login: None,
            cutover: None,
            failure: None,
            complete: false,
        }
    }
    fn terminal_close(&mut self, error: AdmissionError) {
        self.pending.close();
        // Drop the original prelude/parsed buffers immediately so their Drop
        // implementations wipe name and coalesced tail just as before.
        self.pending.prelude = Prelude::new();
        self.parsed = None;
        self.name = None;
        self.login = None;
        if let Some(cutover) = self.cutover.as_mut() {
            cutover.transport_fault();
        }
        self.failure = Some(error);
    }
    /// Poll the actual pending socket; an error cancels and closes the same
    /// pending owner. Dropped socket/login/session are not retained here.
    pub fn poll_hello(&mut self) -> Result<HelloStep, AdmissionError> {
        if self.complete {
            return Err(AdmissionError::Refused);
        }
        if let Some(error) = self.failure {
            return Err(error);
        }
        match self.pending.poll_hello() {
            Ok(step) => Ok(step),
            Err(error) => {
                self.terminal_close(error);
                Err(error)
            }
        }
    }
    /// Advance exactly once from the actual parsed Hello. No caller-provided
    /// name, identity, tail, plan, key, or replacement transport is accepted.
    pub fn into_auth_once(&mut self) -> Result<ConnectionAdmissionOwner, AdmissionError> {
        if self.complete {
            return Err(AdmissionError::Refused);
        }
        if let Some(error) = self.failure {
            return Err(error);
        }
        let result = self.advance();
        if let Err(error) = result {
            self.terminal_close(error);
        }
        result
    }
    fn advance(&mut self) -> Result<ConnectionAdmissionOwner, AdmissionError> {
        self.pending.budget.check().map_err(budget_error)?;
        if !self
            .pending
            .socket
            .as_ref()
            .is_some_and(|socket| socket.is_open())
        {
            return Err(AdmissionError::Socket);
        }
        self.parsed = Some(
            self.pending
                .prelude
                .take_ready()
                .map_err(|_| AdmissionError::Input)?,
        );
        self.name = Some(Name::new(
            self.parsed.as_ref().ok_or(AdmissionError::Input)?.name(),
        )?);
        self.login = self.pending.login.take();
        let login = self.login.as_ref().ok_or(AdmissionError::Refused)?;
        self.pending
            .session
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .nonce(|| {
                login
                    .generate_session_nonce()
                    .map_err(|_| crate::listener_session::ListenerError::Source)
            })
            .map_err(|_| AdmissionError::Cutover)?;
        self.pending.budget.check().map_err(budget_error)?;
        let buffers = self.pending.buffers.take().ok_or(AdmissionError::Cutover)?;
        let login = self.login.take().ok_or(AdmissionError::Refused)?;
        let cutover = match self.pending.plan.take() {
            Some(plan) => {
                match NativeCutover::new_with_plan_retaining_reserved(login, plan, buffers) {
                    Ok(cutover) => cutover,
                    Err((_, login, plan)) => {
                        self.login = Some(login);
                        self.pending.plan = Some(plan);
                        return Err(AdmissionError::Cutover);
                    }
                }
            }
            None => match NativeCutover::new_retaining_reserved(
                login,
                self.pending.budget.deadline(),
                buffers,
            ) {
                Ok(cutover) => cutover,
                Err((_, login)) => {
                    self.login = Some(login);
                    return Err(AdmissionError::Cutover);
                }
            },
        };
        self.cutover = Some(cutover);
        if let Err(error) = self.pending.budget.check() {
            return Err(budget_error(error));
        }
        let tail = self.parsed.as_ref().ok_or(AdmissionError::Input)?.tail();
        if self
            .cutover
            .as_mut()
            .ok_or(AdmissionError::Refused)?
            .receive(tail)
            .is_err()
        {
            return Err(AdmissionError::Cutover);
        }
        if let Err(error) = self.pending.budget.check() {
            return Err(budget_error(error));
        }
        let parts = (
            self.pending.socket.take(),
            self.pending.session.take(),
            self.name.take(),
            self.cutover.take(),
        );
        let (socket, session, name, cutover) = match parts {
            (Some(socket), Some(session), Some(name), Some(cutover)) => {
                (socket, session, name, cutover)
            }
            (socket, session, name, cutover) => {
                self.pending.socket = socket;
                self.pending.session = session;
                self.name = name;
                self.cutover = cutover;
                return Err(AdmissionError::Refused);
            }
        };
        let owner = ConnectionAdmissionOwner::from_prelude(
            socket,
            name,
            cutover,
            session,
            self.pending.budget.clone(),
            self.pending.cancellation.clone(),
        );
        self.pending.transferred = true;
        // The cutover has consumed the coalesced tail; erase the duplicate now.
        self.parsed = None;
        self.complete = true;
        Ok(owner)
    }
    pub fn error(&self) -> Option<AdmissionError> {
        self.failure
    }
    pub fn status(&self) -> RetainedAuthStatus {
        if self.complete {
            RetainedAuthStatus::Transferred
        } else if self.failure.is_some() {
            RetainedAuthStatus::TerminalClosed
        } else {
            RetainedAuthStatus::Active
        }
    }
}

impl Drop for PendingSocketLogin {
    fn drop(&mut self) {
        if !self.transferred {
            self.close();
        }
    }
}

/// Owns the same consumed socket and its private cipher/service attempt. Only
/// PendingSocketLogin can construct this from its private parsed Hello claim.
/// The name is a request claim, never an authenticated identity; claimed UUID
/// is discarded by the prelude. Ambient alias/worker qualification remains required.
/// Neither construction nor the feature flag proves that external containment.
/// No injectable service receipt, UUID, hash, endpoint, mock backend or grant API.
pub struct ConnectionAdmissionOwner {
    socket: SocketCustody,
    cutover: Option<NativeCutover>,
    session: Option<SessionLease<NativeSessionNonce>>,
    service: ServiceOwner,
    lifecycle: state::Lifecycle,
    name: Name,
    budget: AttemptBudget,
    cancellation: Cancellation,
    refusal_staged: bool,
}
impl core::fmt::Debug for ConnectionAdmissionOwner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ConnectionAdmissionOwner { content: [redacted] }")
    }
}
impl ConnectionAdmissionOwner {
    fn from_prelude(
        socket: SocketCustody,
        name: Name,
        cutover: NativeCutover,
        session: SessionLease<NativeSessionNonce>,
        budget: AttemptBudget,
        cancellation: Cancellation,
    ) -> Self {
        Self {
            socket,
            cutover: Some(cutover),
            session: Some(session),
            service: ServiceOwner::new(),
            lifecycle: state::Lifecycle::new(),
            name,
            budget,
            cancellation,
            refusal_staged: false,
        }
    }
    fn check_mut(&mut self) -> Result<(), AdmissionError> {
        if let Err(error) = self.budget.check() {
            self.transport_fault();
            return Err(budget_error(error));
        }
        if self
            .session
            .as_ref()
            .is_none_or(|s| s.cached_nonce().is_err())
        {
            self.transport_fault();
            return Err(AdmissionError::Refused);
        }
        if !self.socket.is_open() {
            self.transport_fault();
            return Err(AdmissionError::Socket);
        }
        if self
            .cutover
            .as_mut()
            .is_none_or(|c| c.poll_deadline().is_err())
        {
            self.transport_fault();
            return Err(AdmissionError::Cutover);
        }
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn is_loopback(&self) -> Result<bool, AdmissionError> {
        self.budget.check().map_err(budget_error)?;
        Ok(self.socket.is_open() && self.socket.is_loopback())
    }
    /// One bounded nonblocking read/write pass on ONLY the consumed socket.
    /// Successful OS counts alone advance output; no supplied bytes/counts can
    /// claim another connection's drain. Counts are not peer acknowledgments.
    /// EOF detection occurs only when this method actually attempts a read; no
    /// asynchronous peer-death monitor runs during service await/result custody.
    pub fn poll_io(&mut self) -> Result<SocketStep, AdmissionError> {
        self.check_mut()?;
        let step = match self.socket.poll(
            self.cutover.as_mut().ok_or(AdmissionError::Refused)?,
            &self.budget,
            self.refusal_staged,
        ) {
            Ok(step) => step,
            Err(_) => {
                self.transport_fault();
                return Err(AdmissionError::Socket);
            }
        };
        if step.closed {
            self.transport_fault();
        } else {
            self.check_mut()?;
        }
        Ok(step)
    }
    pub fn plaintext(&self) -> Result<&[u8], AdmissionError> {
        self.budget.check().map_err(budget_error)?;
        if !self.socket.is_open() {
            return Err(AdmissionError::Socket);
        }
        self.cutover
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .plaintext()
            .map_err(|_| AdmissionError::Cutover)
    }
    /// Bounded trusted local plaintext consumption, not a socket-write receipt.
    pub fn consume_plaintext(&mut self, n: usize) -> Result<(), AdmissionError> {
        self.check_mut()?;
        if self
            .cutover
            .as_mut()
            .is_none_or(|c| c.consume_plaintext(n).is_err())
        {
            self.transport_fault();
            return Err(AdmissionError::Cutover);
        }
        self.check_mut()
    }
    pub fn stage_refusal(&mut self) -> Result<(), AdmissionError> {
        self.check_mut()?;
        if self
            .cutover
            .as_mut()
            .is_none_or(|c| c.stage_refusal().is_err())
        {
            self.transport_fault();
            return Err(AdmissionError::Cutover);
        }
        self.refusal_staged = true;
        self.check_mut()
    }
    pub fn transport_fault(&mut self) {
        self.cancellation.cancel();
        // A checked-close failure belongs to this actual outer socket owner,
        // not merely to the temporary bounded wrapper. Preserve its fields
        // until this outer value is reconciled or naturally destroyed.
        if self.socket.close_failure().is_some() {
            return;
        }
        if let Some(cutover) = self.cutover.as_mut() {
            cutover.transport_fault();
        }
        self.socket.close();
        self.session = None;
    }
    /// Full terminal evidence remains available after the bounded wrapper is
    /// dropped. Destruction itself never establishes reconciliation or closure.
    pub fn close_failure(&self) -> Option<&NativeCloseError> {
        self.socket.close_failure()
    }
    /// Original strict one composition per generation, burned at admitted begin
    /// on FIRST POLL before awaiting. Pre-refusal before begin burns nothing.
    /// Dropping an unpolled future starts nothing. A live future/result exclusively
    /// borrows this owner; socket/cutover mutation cannot overlap it.
    ///
    /// ```compile_fail
    /// use ironleaf_auth_admission_candidate::ConnectionAdmissionOwner;
    /// fn overlap(owner: &mut ConnectionAdmissionOwner) {
    ///     let future = owner.obtain_candidate();
    ///     owner.transport_fault();
    ///     let _retained = std::hint::black_box(future);
    /// }
    /// ```
    pub async fn obtain_candidate(&mut self) -> Result<AdmissionCandidate<'_>, AdmissionError> {
        self.check_mut()?;
        if self.refusal_staged {
            return Err(AdmissionError::Refused);
        }
        let hash = Hash::from_cutover(self.cutover.as_ref().ok_or(AdmissionError::Refused)?)?;
        let expected_attempt = self
            .service
            .attempts()
            .checked_add(1)
            .ok_or(AdmissionError::Exhausted)?;
        let expected_generation = self.service.generation();
        let request = self
            .lifecycle
            .begin(true, self.budget.deadline())
            .map_err(state_error)?;
        let guard = AttemptGuard {
            session: Some(&mut self.session),
            socket: Some(&mut self.socket),
            cancellation: Some(self.cancellation.clone()),
            cutover: Some(&mut self.cutover),
            request: Some(request),
        };
        if guard
            .request
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .generation()
            != expected_generation
        {
            return Err(AdmissionError::Mismatch);
        }
        let profile = self
            .service
            .obtain_candidate(
                self.name.text()?,
                hash.text()?,
                self.budget.deadline(),
                self.cancellation.clone(),
            )
            .await
            .map_err(|error| {
                eprintln!(
                    "Original service diagnostic stage=service-candidate category={}",
                    error.diagnostic_code()
                );
                AdmissionError::Service
            })?;
        let evidence = guard.finish(
            profile,
            hash,
            self.budget.clone(),
            expected_generation,
            expected_attempt,
        )?;
        Ok(AdmissionCandidate { evidence })
    }
    /// Consume actual completed service custody into the same bounded connection.
    /// The preinstalled plan supplies the whole deadline; no identity, deadline
    /// or cleanup assertion can be supplied by the caller.
    ///
    /// ```compile_fail
    /// use ironleaf_auth_admission_candidate::ConnectionAdmissionOwner;
    /// fn cannot_overlap(owner: &mut ConnectionAdmissionOwner) {
    ///     let future = owner.obtain_bounded_session();
    ///     owner.transport_fault();
    ///     let _retained = std::hint::black_box(future);
    /// }
    /// ```
    pub async fn obtain_bounded_session(
        &mut self,
    ) -> Result<BoundedSessionOwner<'_>, AdmissionError> {
        self.obtain_candidate()
            .await?
            .evidence
            .into_bounded_session()
    }
    // No reconnect/replacement/extraction API. A new socket requires a new owner.
}
impl Drop for ConnectionAdmissionOwner {
    fn drop(&mut self) {
        self.transport_fault();
    }
}
struct AttemptGuard<'a> {
    session: Option<&'a mut Option<SessionLease<NativeSessionNonce>>>,
    socket: Option<&'a mut SocketCustody>,
    cancellation: Option<Cancellation>,
    cutover: Option<&'a mut Option<NativeCutover>>,
    request: Option<state::Request<'a>>,
}
impl Drop for AttemptGuard<'_> {
    fn drop(&mut self) {
        if let Some(cancellation) = &self.cancellation {
            cancellation.cancel();
        }
        if let Some(socket) = self.socket.as_mut() {
            socket.close();
        }
        if let Some(cutover) = self.cutover.as_mut() {
            if let Some(cutover) = cutover.as_mut() {
                cutover.transport_fault();
            }
        }
        if let Some(session) = self.session.as_mut() {
            session.take();
        }
    }
}
impl<'a> AttemptGuard<'a> {
    fn finish(
        mut self,
        profile: AdmissionBlocked<'a>,
        hash: Hash,
        budget: AttemptBudget,
        generation: u64,
        service_attempt: u64,
    ) -> Result<Evidence<'a>, AdmissionError> {
        budget.check().map_err(budget_error)?;
        if !self.socket.as_ref().is_some_and(|socket| socket.is_open()) {
            return Err(AdmissionError::Socket);
        }
        let request = self.request.as_ref().ok_or(AdmissionError::Refused)?;
        request.check().map_err(state_error)?;
        if request.generation() != generation
            || request.attempt() == 0
            || profile.generation().map_err(|_| AdmissionError::Service)? != generation
            || profile.attempt().map_err(|_| AdmissionError::Service)? != service_attempt
        {
            return Err(AdmissionError::Mismatch);
        }
        let cutover = self
            .cutover
            .as_mut()
            .and_then(|slot| slot.as_mut())
            .ok_or(AdmissionError::Refused)?;
        cutover
            .poll_deadline()
            .map_err(|_| AdmissionError::Cutover)?;
        hash.matches(cutover)?;
        profile
            .candidate_uuid()
            .map_err(|_| AdmissionError::Service)?;
        budget.check().map_err(budget_error)?;
        let lifecycle = self
            .request
            .take()
            .ok_or(AdmissionError::Refused)?
            .finish()
            .map_err(state_error)?;
        // Consume the sealed service result, synchronously release its Rust
        // bodies/permits, and retain the SAME auth deadline and cancellation.
        // This is not resolver/helper-domain reap or post-auth play authority.
        let profile = profile.release().map_err(|error| {
            eprintln!(
                "Original service diagnostic stage=service-release category={}",
                error.diagnostic_code()
            );
            AdmissionError::Service
        })?;
        budget.check().map_err(budget_error)?;
        // Transfer socket/cipher/cancellation/session custodians together. Incomplete private state is
        // restored to this guard so even that refusal closes every owned part.
        match (
            self.socket.take(),
            self.cancellation.take(),
            self.cutover.take(),
            self.session.take(),
        ) {
            (Some(socket), Some(cancellation), Some(cutover), Some(session)) => Ok(Evidence {
                custody: Some(EvidenceCustody {
                    session,
                    socket,
                    cancellation,
                    cutover,
                    lifecycle,
                    profile,
                    hash,
                    budget,
                    service_attempt,
                }),
            }),
            (socket, cancellation, cutover, session) => {
                self.socket = socket;
                self.cancellation = cancellation;
                self.cutover = cutover;
                self.session = session;
                Err(AdmissionError::Refused)
            }
        }
    }
}
struct EvidenceCustody<'a> {
    session: &'a mut Option<SessionLease<NativeSessionNonce>>,
    socket: &'a mut SocketCustody,
    cancellation: Cancellation,
    cutover: &'a mut Option<NativeCutover>,
    lifecycle: state::Bound<'a>,
    profile: ReleasedProfile<'a>,
    hash: Hash,
    budget: AttemptBudget,
    service_attempt: u64,
}
impl EvidenceCustody<'_> {
    fn cutover(&self) -> Result<&NativeCutover, AdmissionError> {
        self.cutover.as_ref().ok_or(AdmissionError::Refused)
    }
    #[cfg(test)]
    fn cutover_mut(&mut self) -> Result<&mut NativeCutover, AdmissionError> {
        self.cutover.as_mut().ok_or(AdmissionError::Refused)
    }
    #[cfg(test)]
    pub(super) fn session_nonce(&self) -> Result<[u8; 16], AdmissionError> {
        self.check()?;
        self.session
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .cached_nonce()
            .map_err(|_| AdmissionError::Refused)
    }
    pub(super) fn check(&self) -> Result<(), AdmissionError> {
        self.session
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .check()
            .map_err(|_| AdmissionError::Refused)?;
        self.budget.check().map_err(budget_error)?;
        if !self.socket.is_open() {
            return Err(AdmissionError::Socket);
        }
        self.lifecycle.check().map_err(state_error)?;
        if self.lifecycle.deadline().map_err(state_error)? != self.budget.deadline()
            || self
                .profile
                .auth_deadline()
                .map_err(|_| AdmissionError::Service)?
                != self.budget.deadline()
            || self
                .profile
                .generation()
                .map_err(|_| AdmissionError::Service)?
                != self.lifecycle.generation().map_err(state_error)?
            || self
                .profile
                .attempt()
                .map_err(|_| AdmissionError::Service)?
                != self.service_attempt
        {
            return Err(AdmissionError::Mismatch);
        }
        self.hash.matches(self.cutover()?)?;
        self.profile
            .candidate_uuid()
            .map_err(|_| AdmissionError::Service)?;
        self.budget.check().map_err(budget_error)
    }
    fn close(&mut self) {
        self.cancellation.cancel();
        self.socket.close();
        if let Some(cutover) = self.cutover.as_mut() {
            cutover.transport_fault();
        }
        self.session.take();
    }
    #[cfg(test)]
    pub(super) fn deadline(&self) -> Result<Instant, AdmissionError> {
        self.check()?;
        Ok(self.budget.deadline())
    }
    #[cfg(test)]
    pub(super) fn is_loopback(&self) -> Result<bool, AdmissionError> {
        self.check()?;
        Ok(self.socket.is_loopback())
    }
    #[cfg(test)]
    pub(super) fn stage_diagnostic_output(&mut self, bytes: &[u8]) -> Result<(), AdmissionError> {
        let result = (|| {
            self.check()?;
            self.cutover_mut()?
                .stage_diagnostic_output(bytes)
                .map_err(|_| AdmissionError::Cutover)?;
            self.check()
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    #[cfg(test)]
    pub(super) fn cipher_output(&self) -> Result<&[u8], AdmissionError> {
        self.check()?;
        self.cutover()?
            .output()
            .map_err(|_| AdmissionError::Cutover)
    }
    /// Write only this pair's retained output. No foreign ciphertext/count can
    /// claim drain. Pending retains it; successful actual count is consumed once.
    #[cfg(test)]
    pub(super) fn write_cipher(&mut self, maximum: usize) -> Result<Option<usize>, AdmissionError> {
        let result = (|| {
            self.check()?;
            if maximum == 0 || maximum > 4096 {
                return Err(AdmissionError::Input);
            }
            let bytes = self
                .cutover
                .as_ref()
                .ok_or(AdmissionError::Refused)?
                .output()
                .map_err(|_| AdmissionError::Cutover)?;
            let offered = bytes.len().min(maximum);
            if offered == 0 {
                return Ok(None);
            }
            let count = self
                .socket
                .write_cipher(&bytes[..offered], &self.budget)
                .map_err(|_| AdmissionError::Socket)?;
            self.check()?;
            if let Some(n) = count {
                if n == 0 || n > offered {
                    return Err(AdmissionError::Socket);
                }
                self.cutover_mut()?
                    .consume_output(n)
                    .map_err(|_| AdmissionError::Cutover)?;
            }
            self.check()?;
            Ok(count)
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    #[cfg(test)]
    pub(super) fn pending_plaintext(&self) -> Result<bool, AdmissionError> {
        self.check()?;
        Ok(!self
            .cutover()?
            .plaintext()
            .map_err(|_| AdmissionError::Cutover)?
            .is_empty())
    }
    /// Consume retained plaintext first, otherwise read/decrypt one bounded raw
    /// segment from the SAME socket/pair. No detached raw-input injection exists.
    /// Failure clears the caller buffer logically; no optimizer-resistant erasure.
    #[cfg(test)]
    pub(super) fn read_plaintext(
        &mut self,
        output: &mut [u8],
    ) -> Result<Option<usize>, AdmissionError> {
        let result = (|| {
            self.check()?;
            if output.is_empty() || output.len() > 4096 {
                return Err(AdmissionError::Input);
            }
            if self
                .cutover()?
                .plaintext()
                .map_err(|_| AdmissionError::Cutover)?
                .is_empty()
            {
                let mut raw = [0; 4096];
                // Never decrypt more bytes than this phase owner can receive.
                // Otherwise a complete first frame could advance the caller
                // while a coalesced next frame remained hidden in cutover
                // custody and was classified only after output progression.
                let read = self
                    .socket
                    .read_cipher(&mut raw[..output.len()], &self.budget)
                    .map_err(|error| match error {
                        SocketError::Eof => AdmissionError::SocketEof,
                        _ => AdmissionError::Socket,
                    })?;
                self.check()?;
                let Some(n) = read else {
                    return Ok(None);
                };
                if n == 0 || n > raw.len() {
                    return Err(AdmissionError::Socket);
                }
                let decrypted = self
                    .cutover_mut()?
                    .receive(&raw[..n])
                    .map_err(|_| AdmissionError::Cutover);
                raw.fill(0);
                decrypted?;
                self.check()?;
            }
            let plain = self
                .cutover()?
                .plaintext()
                .map_err(|_| AdmissionError::Cutover)?;
            let count = plain.len().min(output.len());
            if count == 0 {
                return Err(AdmissionError::Cutover);
            }
            output[..count].copy_from_slice(&plain[..count]);
            self.check()?;
            self.cutover_mut()?
                .consume_plaintext(count)
                .map_err(|_| AdmissionError::Cutover)?;
            self.check()?;
            Ok(Some(count))
        })();
        if result.is_err() {
            output.fill(0);
            self.close();
        }
        result
    }
    pub(crate) fn uuid(&self) -> Result<[u8; 16], AdmissionError> {
        self.check()?;
        self.profile
            .candidate_uuid()
            .map_err(|_| AdmissionError::Service)
    }
    pub(crate) fn name(&self) -> Result<&str, AdmissionError> {
        self.check()?;
        self.profile
            .requested_name()
            .map_err(|_| AdmissionError::Service)
    }
    pub(crate) fn returned_name(&self) -> Result<Option<&str>, AdmissionError> {
        self.check()?;
        self.profile
            .returned_name()
            .map_err(|_| AdmissionError::Service)
    }
    pub(crate) fn properties(&self) -> Result<&[ProfileProperty], AdmissionError> {
        self.check()?;
        self.profile
            .properties()
            .map_err(|_| AdmissionError::Service)
    }
    pub(crate) fn actions(&self) -> Result<&[ProfileAction], AdmissionError> {
        self.check()?;
        self.profile.actions().map_err(|_| AdmissionError::Service)
    }
    pub(crate) fn generation(&self) -> Result<u64, AdmissionError> {
        self.check()?;
        self.lifecycle.generation().map_err(state_error)
    }
    pub(crate) fn attempt(&self) -> Result<u64, AdmissionError> {
        self.check()?;
        self.lifecycle.attempt().map_err(state_error)
    }
}

pub(crate) struct Evidence<'a> {
    custody: Option<EvidenceCustody<'a>>,
}
impl Drop for Evidence<'_> {
    fn drop(&mut self) {
        if let Some(custody) = self.custody.as_mut() {
            custody.close();
        }
    }
}
impl<'a> Evidence<'a> {
    fn held(&self) -> Result<&EvidenceCustody<'a>, AdmissionError> {
        self.custody.as_ref().ok_or(AdmissionError::Refused)
    }
    #[cfg(test)]
    fn held_mut(&mut self) -> Result<&mut EvidenceCustody<'a>, AdmissionError> {
        self.custody.as_mut().ok_or(AdmissionError::Refused)
    }
    #[cfg(test)]
    pub(crate) fn check(&self) -> Result<(), AdmissionError> {
        self.held()?.check()
    }
    pub(crate) fn uuid(&self) -> Result<[u8; 16], AdmissionError> {
        self.held()?.uuid()
    }
    pub(crate) fn name(&self) -> Result<&str, AdmissionError> {
        self.held()?.name()
    }
    pub(crate) fn returned_name(&self) -> Result<Option<&str>, AdmissionError> {
        self.held()?.returned_name()
    }
    pub(crate) fn properties(&self) -> Result<&[ProfileProperty], AdmissionError> {
        self.held()?.properties()
    }
    pub(crate) fn actions(&self) -> Result<&[ProfileAction], AdmissionError> {
        self.held()?.actions()
    }
    pub(crate) fn generation(&self) -> Result<u64, AdmissionError> {
        self.held()?.generation()
    }
    pub(crate) fn attempt(&self) -> Result<u64, AdmissionError> {
        self.held()?.attempt()
    }
    #[cfg(test)]
    pub(crate) fn session_nonce(&self) -> Result<[u8; 16], AdmissionError> {
        self.held()?.session_nonce()
    }
    #[cfg(test)]
    pub(crate) fn deadline(&self) -> Result<Instant, AdmissionError> {
        self.held()?.deadline()
    }
    #[cfg(test)]
    pub(crate) fn is_loopback(&self) -> Result<bool, AdmissionError> {
        self.held()?.is_loopback()
    }
    #[cfg(test)]
    pub(crate) fn cipher_output(&self) -> Result<&[u8], AdmissionError> {
        self.held()?.cipher_output()
    }
    #[cfg(test)]
    pub(crate) fn pending_plaintext(&self) -> Result<bool, AdmissionError> {
        self.held()?.pending_plaintext()
    }
    #[cfg(test)]
    pub(crate) fn stage_diagnostic_output(&mut self, bytes: &[u8]) -> Result<(), AdmissionError> {
        self.held_mut()?.stage_diagnostic_output(bytes)
    }
    #[cfg(test)]
    pub(crate) fn write_cipher(&mut self, maximum: usize) -> Result<Option<usize>, AdmissionError> {
        self.held_mut()?.write_cipher(maximum)
    }
    #[cfg(test)]
    pub(crate) fn read_plaintext(
        &mut self,
        output: &mut [u8],
    ) -> Result<Option<usize>, AdmissionError> {
        self.held_mut()?.read_plaintext(output)
    }
    fn into_bounded_session(mut self) -> Result<BoundedSessionOwner<'a>, AdmissionError> {
        self.held()?.check()?;
        let custody = self.custody.take().ok_or(AdmissionError::Refused)?;
        let EvidenceCustody {
            session,
            socket,
            cancellation,
            cutover,
            lifecycle,
            profile,
            hash: _,
            budget,
            service_attempt,
        } = custody;
        let mut guard = SessionTransferGuard {
            session: Some(session),
            socket: Some(socket),
            cancellation: Some(cancellation),
        };
        let original = cutover.take().ok_or(AdmissionError::Refused)?;
        let (mut native, profile) = original
            .into_bounded_session(profile)
            .map_err(|_| AdmissionError::Cutover)?;
        let whole_deadline = native.whole_deadline();
        let policy = native.profile();
        let lifecycle = lifecycle
            .into_session_with_policy(whole_deadline, policy)
            .map_err(state_error)?;
        let budget = budget
            .into_session_with_policy(whole_deadline, policy)
            .map_err(budget_error)?;
        native
            .poll_deadline()
            .map_err(|_| AdmissionError::Cutover)?;
        budget.check().map_err(budget_error)?;
        match (
            guard.session.take(),
            guard.socket.take(),
            guard.cancellation.take(),
        ) {
            (Some(session), Some(socket), Some(cancellation)) => {
                let mut bounded = BoundedSessionOwner {
                    session,
                    socket,
                    cancellation,
                    cutover: native,
                    lifecycle,
                    profile,
                    budget,
                    service_attempt,
                    close_state: NativeCloseState::Active,
                    close_identity: None,
                    checked_terminal_policy: false,
                    automatic_close_receipt: None,
                };
                bounded.check()?;
                // Snapshot only after actual authentication and all bounded
                // lineage checks. Cleanup may later outlive its action deadline.
                bounded.close_identity = Some(bounded.session_identity()?);
                Ok(bounded)
            }
            (session, socket, cancellation) => {
                guard.session = session;
                guard.socket = socket;
                guard.cancellation = cancellation;
                Err(AdmissionError::Refused)
            }
        }
    }
}
struct SessionTransferGuard<'a> {
    session: Option<&'a mut Option<SessionLease<NativeSessionNonce>>>,
    socket: Option<&'a mut SocketCustody>,
    cancellation: Option<Cancellation>,
}
impl Drop for SessionTransferGuard<'_> {
    fn drop(&mut self) {
        if let Some(cancellation) = &self.cancellation {
            cancellation.cancel();
        }
        if let Some(socket) = self.socket.as_mut() {
            socket.close();
        }
        if let Some(session) = self.session.as_mut() {
            session.take();
        }
    }
}

/// Finite private session custody produced only by actual completed authentication.
/// Owns the retained native pair and exclusively borrows the same physical socket,
/// listener lease, service lineage and lifecycle. Public admission remains blocked.
///
/// ```compile_fail
/// use ironleaf_auth_admission_candidate::BoundedSessionOwner;
/// fn cannot_forge(existing: BoundedSessionOwner<'_>) {
///     let _session = BoundedSessionOwner { ..existing };
/// }
/// ```
pub struct BoundedSessionOwner<'a> {
    session: &'a mut Option<SessionLease<NativeSessionNonce>>,
    socket: &'a mut SocketCustody,
    cancellation: Cancellation,
    cutover: NativeSessionCutover,
    lifecycle: state::SessionBound<'a>,
    profile: SessionProfile<'a>,
    budget: SessionBudget,
    service_attempt: u64,
    close_state: NativeCloseState,
    close_identity: Option<NativeSessionIdentity>,
    checked_terminal_policy: bool,
    automatic_close_receipt: Option<NativeCloseReceipt>,
}

/// Exact listener-domain/lease and authenticated lineage sampled while live.
/// This observation alone proves neither shutdown nor retirement.
#[derive(Clone)]
pub struct NativeSessionIdentity {
    lease: SessionIdentity<NativeSessionNonce>,
    generation: u64,
    attempt: u64,
}
impl NativeSessionIdentity {
    fn matches(&self, other: &Self) -> bool {
        self.lease.matches(&other.lease)
            && self.generation == other.generation
            && self.attempt == other.attempt
    }
}
impl core::fmt::Debug for NativeSessionIdentity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("NativeSessionIdentity { content: [redacted] }")
    }
}

/// One non-cloneable successful actual shutdown and exact lease retirement.
/// Does not prove pending output was drained, remote delivery, task completion
/// or supervisor retirement. The concrete compositor retains those obligations.
#[must_use = "consume the exact native closure receipt in its owning compositor"]
pub struct NativeCloseReceipt {
    identity: NativeSessionIdentity,
    _shutdown: SocketShutdown,
    retirement: SessionRetirement<NativeSessionNonce>,
}
impl NativeCloseReceipt {
    pub fn matches(&self, identity: &NativeSessionIdentity) -> bool {
        self.identity.matches(identity) && self.retirement.matches(&identity.lease)
    }
}
impl core::fmt::Debug for NativeCloseReceipt {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("NativeCloseReceipt { content: [redacted] }")
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeLeaseRetirementError {
    Capacity,
    Exhausted,
    Stale,
    Busy,
    Poisoned,
    Source,
    NotReady,
}
impl From<crate::listener_session::ListenerError> for NativeLeaseRetirementError {
    fn from(error: crate::listener_session::ListenerError) -> Self {
        use crate::listener_session::ListenerError as E;
        match error {
            E::Capacity => Self::Capacity,
            E::Exhausted => Self::Exhausted,
            E::Stale => Self::Stale,
            E::Busy => Self::Busy,
            E::Poisoned => Self::Poisoned,
            E::Source => Self::Source,
            E::NotReady => Self::NotReady,
        }
    }
}
#[derive(Debug, Clone)]
pub enum NativeCloseError {
    AlreadyAttempted,
    Identity(AdmissionError),
    MissingLease,
    Lease(NativeLeaseRetirementError),
    /// Retains the complete original syscall error, not only its category.
    Shutdown(Arc<std::io::Error>),
}
enum NativeCloseState {
    Active,
    Attempting,
    Failed(NativeCloseError),
    Succeeded,
}
impl core::fmt::Debug for BoundedSessionOwner<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("BoundedSessionOwner { content: [redacted] }")
    }
}
impl Drop for BoundedSessionOwner<'_> {
    fn drop(&mut self) {
        // Drop is never the checked producer and cannot mint a cached receipt.
        self.close_legacy();
    }
}
impl BoundedSessionOwner<'_> {
    fn close(&mut self) {
        if !self.checked_terminal_policy {
            self.close_legacy();
            return;
        }
        if matches!(self.close_state, NativeCloseState::Active) {
            // The producer retains a complete failure in both the actual outer
            // owner and its terminal latch before returning this error copy.
            self.automatic_close_receipt = self.close_checked().ok();
        }
    }
    fn close_legacy(&mut self) {
        // Explicit failure keeps the same borrowed socket and lease in their
        // owners. Best-effort close/Drop can never upgrade it into a receipt.
        if !matches!(self.close_state, NativeCloseState::Active) {
            return;
        }
        self.cancellation.cancel();
        self.socket.close();
        self.cutover.transport_fault();
        self.session.take();
    }
    /// Opt in only to checked terminal resource handling on this actual owner.
    /// This infallible policy setter grants no authentication, action or output
    /// authority. The concrete shared compositor enables it before ACK I/O.
    pub fn enable_checked_terminal_policy(&mut self) {
        self.checked_terminal_policy = true;
        self.socket.enable_checked_terminal_policy();
    }
    pub fn profile(&self) -> Result<ironleaf_session_policy::SessionPolicy, AdmissionError> {
        self.check()?;
        Ok(self.cutover.profile())
    }
    pub fn check(&self) -> Result<(), AdmissionError> {
        if !matches!(self.close_state, NativeCloseState::Active) {
            return Err(AdmissionError::Refused);
        }
        self.budget.check().map_err(budget_error)?;
        self.session
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .check()
            .map_err(|_| AdmissionError::Refused)?;
        if !self.socket.is_open() {
            return Err(AdmissionError::Socket);
        }
        self.lifecycle.check().map_err(state_error)?;
        self.profile.check().map_err(|_| AdmissionError::Service)?;
        if self.profile.whole_deadline() != self.budget.deadline()
            || self.lifecycle.deadline() != self.budget.deadline()
            || self.cutover.whole_deadline() != self.budget.deadline()
            || self.profile.auth_deadline() != self.lifecycle.auth_deadline()
            || self
                .profile
                .generation()
                .map_err(|_| AdmissionError::Service)?
                != self.lifecycle.generation().map_err(state_error)?
            || self
                .profile
                .attempt()
                .map_err(|_| AdmissionError::Service)?
                != self.service_attempt
        {
            return Err(AdmissionError::Mismatch);
        }
        self.cutover
            .cipher_usage()
            .map_err(|_| AdmissionError::Cutover)?
            .ok_or(AdmissionError::Refused)?;
        self.budget.check().map_err(budget_error)
    }
    pub fn session_identity(&self) -> Result<NativeSessionIdentity, AdmissionError> {
        self.check()?;
        let lease = self
            .session
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .identity()
            .map_err(|_| AdmissionError::Refused)?;
        Ok(NativeSessionIdentity {
            lease,
            generation: self.lifecycle.generation().map_err(state_error)?,
            attempt: self.service_attempt,
        })
    }
    pub fn close_failure(&self) -> Option<&NativeCloseError> {
        match &self.close_state {
            NativeCloseState::Failed(error) => Some(error),
            _ => None,
        }
    }
    /// Explicit checked shutdown on this actual socket and exact live lease.
    /// An unsuccessful attempt is terminal; subsequent calls return no receipt
    /// and perform no syscall or retirement retry. All owning fields remain.
    /// Under the shared-only opt-in policy, terminal I/O may already have made
    /// this exact successful transition. This call then moves its retained
    /// receipt once; it does not repeat the transition or manufacture a receipt.
    pub fn close_checked(&mut self) -> Result<NativeCloseReceipt, NativeCloseError> {
        match &self.close_state {
            NativeCloseState::Active => {}
            NativeCloseState::Failed(error) => return Err(error.clone()),
            NativeCloseState::Succeeded => {
                // This is the same actual receipt produced by terminal I/O,
                // moved once. No syscall, retry or new proof is performed here.
                return self
                    .automatic_close_receipt
                    .take()
                    .ok_or(NativeCloseError::AlreadyAttempted);
            }
            _ => return Err(NativeCloseError::AlreadyAttempted),
        }
        let identity = (|| {
            // Preserve the exact lease refusal rather than flattening a busy,
            // poisoned or obsolete slot into the public admission category.
            let lease = self
                .session
                .as_ref()
                .ok_or(NativeCloseError::MissingLease)?
                .identity()
                .map_err(|error| NativeCloseError::Lease(error.into()))?;
            let authenticated = self
                .close_identity
                .as_ref()
                .ok_or(NativeCloseError::Identity(AdmissionError::Refused))?;
            // These are cleanup checks over immutable, exclusively retained
            // authenticated lineage. Deadline/cancellation checks still gate
            // every action; they cannot prevent cleanup of this same custody.
            if !authenticated.lease.matches(&lease)
                || authenticated.attempt != self.service_attempt
                || self.profile.whole_deadline() != self.budget.deadline()
                || self.lifecycle.deadline() != self.budget.deadline()
                || self.cutover.whole_deadline() != self.budget.deadline()
                || self.profile.auth_deadline() != self.lifecycle.auth_deadline()
            {
                return Err(NativeCloseError::Identity(AdmissionError::Mismatch));
            }
            Ok(authenticated.clone())
        })();
        // Burn the attempt even when prevalidation refuses: no later changed
        // state can upgrade an earlier unknown closure into success.
        self.close_state = NativeCloseState::Attempting;
        let outcome: Result<NativeCloseReceipt, NativeCloseError> = (|| {
            let identity = identity?;
            // Prevalidate the exact live lease before any socket effect.
            self.session
                .as_ref()
                .ok_or(NativeCloseError::MissingLease)?
                .check()
                .map_err(|error| NativeCloseError::Lease(error.into()))?;
            self.cancellation.cancel();
            let shutdown = self
                .socket
                .shutdown_checked()
                .map_err(|error| NativeCloseError::Shutdown(Arc::new(error)))?;
            let retirement = self
                .session
                .as_mut()
                .ok_or(NativeCloseError::MissingLease)?
                .retire_checked()
                .map_err(|error| NativeCloseError::Lease(error.into()))?;
            self.cutover.transport_fault();
            Ok(NativeCloseReceipt {
                identity,
                _shutdown: shutdown,
                retirement,
            })
        })();
        match outcome {
            Ok(receipt) => {
                self.close_state = NativeCloseState::Succeeded;
                Ok(receipt)
            }
            Err(error) => {
                if let Some(identity) = &self.close_identity {
                    identity.lease.quarantine();
                }
                if let Some(lease) = self.session.as_mut() {
                    lease.quarantine_retirement();
                }
                self.socket.retain_close_failure(error.clone());
                self.close_state = NativeCloseState::Failed(error.clone());
                Err(error)
            }
        }
    }
    pub fn session_nonce(&self) -> Result<[u8; 16], AdmissionError> {
        self.check()?;
        self.session
            .as_ref()
            .ok_or(AdmissionError::Refused)?
            .cached_nonce()
            .map_err(|_| AdmissionError::Refused)
    }
    pub fn enter_play(&mut self) -> Result<(), AdmissionError> {
        let result = (|| {
            self.check()?;
            self.cutover
                .enter_play()
                .map_err(|_| AdmissionError::Cutover)?;
            self.check()
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    pub fn action(&mut self) -> Result<(), AdmissionError> {
        let result = (|| {
            self.check()?;
            self.cutover.action().map_err(|_| AdmissionError::Cutover)?;
            self.check()
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    pub fn stage_shutdown_output(&mut self, bytes: &[u8]) -> Result<(), AdmissionError> {
        let result = (|| {
            self.check()?;
            self.cutover
                .stage_shutdown_output(bytes)
                .map_err(|_| AdmissionError::Cutover)?;
            self.check()
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    pub fn cipher_usage(
        &self,
    ) -> Result<ironleaf_native_offline_candidate::NativeDuplexUsage, AdmissionError> {
        self.check()?;
        self.cutover
            .cipher_usage()
            .map_err(|_| AdmissionError::Cutover)?
            .ok_or(AdmissionError::Refused)
    }
    pub fn deadline(&self) -> Result<Instant, AdmissionError> {
        self.check()?;
        Ok(self.budget.deadline())
    }
    pub fn is_loopback(&self) -> Result<bool, AdmissionError> {
        self.check()?;
        Ok(self.socket.is_loopback())
    }
    pub fn stage_output(&mut self, bytes: &[u8]) -> Result<(), AdmissionError> {
        let result = (|| {
            self.check()?;
            self.cutover
                .stage_session_output(bytes)
                .map_err(|_| AdmissionError::Cutover)?;
            self.check()
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    pub fn cipher_output(&self) -> Result<&[u8], AdmissionError> {
        self.check()?;
        self.cutover.output().map_err(|_| AdmissionError::Cutover)
    }
    /// Write only this pair's retained output. No foreign ciphertext/count can
    /// claim drain. Pending retains it; successful actual count is consumed once.
    /// A final shutdown count remains successful while the same custody closes.
    pub fn write_cipher(&mut self, maximum: usize) -> Result<Option<usize>, AdmissionError> {
        let result = (|| {
            self.check()?;
            if maximum == 0 || maximum > 4096 {
                return Err(AdmissionError::Input);
            }
            let bytes = self.cutover.output().map_err(|_| AdmissionError::Cutover)?;
            let offered = bytes.len().min(maximum);
            if offered == 0 {
                return Ok(None);
            }
            let count = self
                .socket
                .write_cipher(&bytes[..offered], &self.budget)
                .map_err(|_| AdmissionError::Socket)?;
            self.check()?;
            if let Some(n) = count {
                if n == 0 || n > offered {
                    return Err(AdmissionError::Socket);
                }
                let shutdown_drained = self
                    .cutover
                    .consume_output(n)
                    .map_err(|_| AdmissionError::Cutover)?;
                if shutdown_drained {
                    // This count came from the same socket write and consumed
                    // the final retained shutdown bytes. The pair now closes
                    // intentionally; check its clock before reporting the count.
                    self.budget.check().map_err(budget_error)?;
                    self.close();
                    return Ok(Some(n));
                }
            }
            self.check()?;
            Ok(count)
        })();
        if result.is_err() {
            self.close();
        }
        result
    }
    pub fn pending_plaintext(&self) -> Result<bool, AdmissionError> {
        self.check()?;
        Ok(!self
            .cutover
            .plaintext()
            .map_err(|_| AdmissionError::Cutover)?
            .is_empty())
    }
    /// Consume retained plaintext first, otherwise read/decrypt one bounded raw
    /// segment from the SAME socket/pair. No detached raw-input injection exists.
    /// Failure clears the caller buffer logically; no optimizer-resistant erasure.
    pub fn read_plaintext(&mut self, output: &mut [u8]) -> Result<Option<usize>, AdmissionError> {
        let result = (|| {
            self.check()?;
            if output.is_empty() || output.len() > 4096 {
                return Err(AdmissionError::Input);
            }
            if self
                .cutover
                .plaintext()
                .map_err(|_| AdmissionError::Cutover)?
                .is_empty()
            {
                let mut raw = [0; 4096];
                // Keep every newly decrypted byte in the caller's current
                // bounded phase buffer; no coalesced tail may be hidden behind
                // a successful logical read.
                let read = self
                    .socket
                    .read_cipher(&mut raw[..output.len()], &self.budget)
                    .map_err(|error| match error {
                        SocketError::Eof => AdmissionError::SocketEof,
                        _ => AdmissionError::Socket,
                    })?;
                self.check()?;
                let Some(n) = read else {
                    return Ok(None);
                };
                if n == 0 || n > raw.len() {
                    return Err(AdmissionError::Socket);
                }
                let decrypted = self
                    .cutover
                    .receive(&raw[..n])
                    .map_err(|_| AdmissionError::Cutover);
                raw.fill(0);
                decrypted?;
                self.check()?;
            }
            let plain = self
                .cutover
                .plaintext()
                .map_err(|_| AdmissionError::Cutover)?;
            let count = plain.len().min(output.len());
            if count == 0 {
                return Err(AdmissionError::Cutover);
            }
            output[..count].copy_from_slice(&plain[..count]);
            self.check()?;
            self.cutover
                .consume_plaintext(count)
                .map_err(|_| AdmissionError::Cutover)?;
            self.check()?;
            Ok(Some(count))
        })();
        if result.is_err() {
            output.fill(0);
            self.close();
        }
        result
    }
    pub fn uuid(&self) -> Result<[u8; 16], AdmissionError> {
        self.check()?;
        self.profile
            .candidate_uuid()
            .map_err(|_| AdmissionError::Service)
    }
    pub fn name(&self) -> Result<&str, AdmissionError> {
        self.check()?;
        self.profile
            .requested_name()
            .map_err(|_| AdmissionError::Service)
    }
    pub fn returned_name(&self) -> Result<Option<&str>, AdmissionError> {
        self.check()?;
        self.profile
            .returned_name()
            .map_err(|_| AdmissionError::Service)
    }
    pub fn properties(&self) -> Result<&[ProfileProperty], AdmissionError> {
        self.check()?;
        self.profile
            .properties()
            .map_err(|_| AdmissionError::Service)
    }
    pub fn actions(&self) -> Result<&[ProfileAction], AdmissionError> {
        self.check()?;
        self.profile.actions().map_err(|_| AdmissionError::Service)
    }
    pub fn generation(&self) -> Result<u64, AdmissionError> {
        self.check()?;
        self.lifecycle.generation().map_err(state_error)
    }
    pub fn attempt(&self) -> Result<u64, AdmissionError> {
        self.check()?;
        self.lifecycle.attempt().map_err(state_error)
    }
}

#[cfg(test)]
#[path = "actual_retention_tests.rs"]
mod retention_tests;
