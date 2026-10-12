//! Actual opaque native owner + actual sealed service path, never mock providers.
use crate::{
    AdmissionCandidate, AdmissionError,
    socket::{SocketCustody, SocketStep},
    state,
};
use ironleaf_attempt_budget_candidate::{AttemptBudget, BudgetError, Cancellation};
use ironleaf_auth_json_candidate::profile::{ProfileAction, ProfileProperty};
use ironleaf_cipher_cutover_candidate::NativeCutover;
use ironleaf_native_offline_candidate::NativeLogin;
use ironleaf_session_service_candidate::{AdmissionBlocked, ServiceOwner};
use std::{net::TcpStream, time::Instant};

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

/// Owns one consumed socket and its private cipher/service attempt. Caller must
/// supply exclusive ambient socket custody (preexisting FD aliases cannot be
/// detected here) and a qualified isolated worker. Name is still a caller claim:
/// bounded same-socket handshake/Login Hello parsing remains a separate gate.
/// Neither construction nor the feature flag proves that external containment.
/// No injectable service receipt, UUID, hash, endpoint, mock backend or grant API.
pub struct ConnectionAdmissionOwner {
    socket: SocketCustody,
    cutover: NativeCutover,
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
    pub fn new(
        stream: TcpStream,
        name: &str,
        login: NativeLogin,
        deadline: Instant,
        cancellation: Cancellation,
    ) -> Result<Self, AdmissionError> {
        let name = Name::new(name)?;
        let budget = AttemptBudget::new(deadline, cancellation.clone()).map_err(budget_error)?;
        budget.check().map_err(budget_error)?;
        let socket = SocketCustody::new(stream).map_err(|_| AdmissionError::Socket)?;
        let cutover = NativeCutover::new(login, deadline).map_err(|_| AdmissionError::Cutover)?;
        Ok(Self {
            socket,
            cutover,
            service: ServiceOwner::new(),
            lifecycle: state::Lifecycle::new(),
            name,
            budget,
            cancellation,
            refusal_staged: false,
        })
    }
    fn check_mut(&mut self) -> Result<(), AdmissionError> {
        if let Err(error) = self.budget.check() {
            self.transport_fault();
            return Err(budget_error(error));
        }
        if !self.socket.is_open() {
            self.transport_fault();
            return Err(AdmissionError::Socket);
        }
        if self.cutover.poll_deadline().is_err() {
            self.transport_fault();
            return Err(AdmissionError::Cutover);
        }
        Ok(())
    }
    /// One bounded nonblocking read/write pass on ONLY the consumed socket.
    /// Successful OS counts alone advance output; no supplied bytes/counts can
    /// claim another connection's drain. Counts are not peer acknowledgments.
    /// EOF detection occurs only when this method actually attempts a read; no
    /// asynchronous peer-death monitor runs during service await/result custody.
    pub fn poll_io(&mut self) -> Result<SocketStep, AdmissionError> {
        self.check_mut()?;
        let step = match self
            .socket
            .poll(&mut self.cutover, &self.budget, self.refusal_staged)
        {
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
            .plaintext()
            .map_err(|_| AdmissionError::Cutover)
    }
    /// Bounded trusted local plaintext consumption, not a socket-write receipt.
    pub fn consume_plaintext(&mut self, n: usize) -> Result<(), AdmissionError> {
        self.check_mut()?;
        if self.cutover.consume_plaintext(n).is_err() {
            self.transport_fault();
            return Err(AdmissionError::Cutover);
        }
        self.check_mut()
    }
    pub fn stage_refusal(&mut self) -> Result<(), AdmissionError> {
        self.check_mut()?;
        if self.cutover.stage_refusal().is_err() {
            self.transport_fault();
            return Err(AdmissionError::Cutover);
        }
        self.refusal_staged = true;
        self.check_mut()
    }
    pub fn transport_fault(&mut self) {
        self.cancellation.cancel();
        self.cutover.transport_fault();
        self.socket.close();
    }
    /// Original strict one composition per generation, burned at admitted begin
    /// on FIRST POLL before awaiting. Pre-refusal before begin burns nothing.
    /// Dropping an unpolled future starts nothing. A live future/result exclusively
    /// borrows this owner; reconnect/cutover mutation cannot overlap it.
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
        let hash = Hash::from_cutover(&self.cutover)?;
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
            .map_err(|_| AdmissionError::Service)?;
        let evidence = guard.finish(
            profile,
            hash,
            self.budget.clone(),
            expected_generation,
            expected_attempt,
        )?;
        Ok(AdmissionCandidate { evidence })
    }
    // No reconnect/replacement/extraction API. A new socket requires a new owner.
}
impl Drop for ConnectionAdmissionOwner {
    fn drop(&mut self) {
        self.transport_fault();
    }
}
struct AttemptGuard<'a> {
    socket: Option<&'a mut SocketCustody>,
    cancellation: Option<Cancellation>,
    cutover: Option<&'a mut NativeCutover>,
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
            cutover.transport_fault();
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
        let cutover = self.cutover.as_mut().ok_or(AdmissionError::Refused)?;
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
        // Transfer all three custodians together. Incomplete private state is
        // restored to this guard so even that refusal closes every owned part.
        match (
            self.socket.take(),
            self.cancellation.take(),
            self.cutover.take(),
        ) {
            (Some(socket), Some(cancellation), Some(cutover)) => Ok(Evidence {
                socket,
                cancellation,
                cutover,
                lifecycle,
                profile,
                hash,
                budget,
                service_attempt,
            }),
            (socket, cancellation, cutover) => {
                self.socket = socket;
                self.cancellation = cancellation;
                self.cutover = cutover;
                Err(AdmissionError::Refused)
            }
        }
    }
}
pub(crate) struct Evidence<'a> {
    socket: &'a mut SocketCustody,
    cancellation: Cancellation,
    cutover: &'a mut NativeCutover,
    lifecycle: state::Bound<'a>,
    profile: AdmissionBlocked<'a>,
    hash: Hash,
    budget: AttemptBudget,
    service_attempt: u64,
}
impl Drop for Evidence<'_> {
    fn drop(&mut self) {
        self.cancellation.cancel();
        self.socket.close();
        self.cutover.transport_fault();
    }
}
impl Evidence<'_> {
    fn check(&self) -> Result<(), AdmissionError> {
        self.budget.check().map_err(budget_error)?;
        if !self.socket.is_open() {
            return Err(AdmissionError::Socket);
        }
        self.lifecycle.check().map_err(state_error)?;
        if self.lifecycle.deadline().map_err(state_error)? != self.budget.deadline()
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
        self.hash.matches(self.cutover)?;
        self.profile
            .candidate_uuid()
            .map_err(|_| AdmissionError::Service)?;
        self.budget.check().map_err(budget_error)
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
