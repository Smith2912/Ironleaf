//! Actual opaque native owner + actual sealed service path, never mock providers.
use crate::{AdmissionCandidate, AdmissionError, state};
use ironleaf_attempt_budget_candidate::{AttemptBudget, BudgetError, Cancellation};
use ironleaf_auth_json_candidate::profile::{ProfileAction, ProfileProperty};
use ironleaf_cipher_cutover_candidate::{CutoverStep, NativeCutover};
use ironleaf_native_offline_candidate::NativeLogin;
use ironleaf_session_service_candidate::{AdmissionBlocked, ServiceOwner};
use std::time::Instant;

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

/// Caller must attach this owner to its actual socket and isolated attempt worker.
/// Neither construction nor the feature flag proves that external containment.
/// No injectable service receipt, UUID, hash, endpoint, mock backend or grant API.
pub struct ConnectionAdmissionOwner {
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
        name: &str,
        login: NativeLogin,
        deadline: Instant,
        cancellation: Cancellation,
    ) -> Result<Self, AdmissionError> {
        let name = Name::new(name)?;
        let budget = AttemptBudget::new(deadline, cancellation.clone()).map_err(budget_error)?;
        budget.check().map_err(budget_error)?;
        let cutover = NativeCutover::new(login, deadline).map_err(|_| AdmissionError::Cutover)?;
        Ok(Self {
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
            self.cutover.transport_fault();
            return Err(budget_error(error));
        }
        self.cutover
            .poll_deadline()
            .map_err(|_| AdmissionError::Cutover)
    }
    pub fn receive(&mut self, bytes: &[u8]) -> Result<(), AdmissionError> {
        self.check_mut()?;
        self.cutover
            .receive(bytes)
            .map_err(|_| AdmissionError::Cutover)?;
        self.check_mut()
    }
    pub fn process_key(&mut self) -> Result<CutoverStep, AdmissionError> {
        self.check_mut()?;
        let step = self
            .cutover
            .process_key()
            .map_err(|_| AdmissionError::Cutover)?;
        self.check_mut()?;
        Ok(step)
    }
    pub fn output(&self) -> Result<&[u8], AdmissionError> {
        self.budget.check().map_err(budget_error)?;
        self.cutover.output().map_err(|_| AdmissionError::Cutover)
    }
    pub fn consume_output(&mut self, n: usize) -> Result<(), AdmissionError> {
        self.check_mut()?;
        self.cutover
            .consume_output(n)
            .map_err(|_| AdmissionError::Cutover)
    }
    pub fn plaintext(&self) -> Result<&[u8], AdmissionError> {
        self.budget.check().map_err(budget_error)?;
        self.cutover
            .plaintext()
            .map_err(|_| AdmissionError::Cutover)
    }
    pub fn consume_plaintext(&mut self, n: usize) -> Result<(), AdmissionError> {
        self.check_mut()?;
        self.cutover
            .consume_plaintext(n)
            .map_err(|_| AdmissionError::Cutover)
    }
    pub fn stage_refusal(&mut self) -> Result<(), AdmissionError> {
        self.check_mut()?;
        self.cutover
            .stage_refusal()
            .map_err(|_| AdmissionError::Cutover)?;
        self.refusal_staged = true;
        self.check_mut()
    }
    pub fn transport_fault(&mut self) {
        self.cancellation.cancel();
        self.cutover.transport_fault();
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
    /// Stages every fallible input before committing service/lifecycle counters.
    /// Consumes the provided fresh login on failure; preserves the existing owner.
    /// Native one-construction policy currently prevents practical same-worker reuse.
    pub fn reconnect(
        &mut self,
        name: &str,
        login: NativeLogin,
        deadline: Instant,
        cancellation: Cancellation,
    ) -> Result<(), AdmissionError> {
        let next = self.lifecycle.preflight_reconnect().map_err(state_error)?;
        if self.service.generation().checked_add(1) != Some(next) {
            return Err(AdmissionError::Exhausted);
        }
        let name = Name::new(name)?;
        let budget = AttemptBudget::new(deadline, cancellation.clone()).map_err(budget_error)?;
        budget.check().map_err(budget_error)?;
        let cutover = NativeCutover::new(login, deadline).map_err(|_| AdmissionError::Cutover)?;
        // No await/external mutation between checked preflight and these commits.
        self.service
            .reconnect()
            .map_err(|_| AdmissionError::Exhausted)?;
        self.lifecycle.reconnect().map_err(state_error)?;
        self.cutover = cutover;
        self.name = name;
        self.budget = budget;
        self.cancellation = cancellation;
        self.refusal_staged = false;
        Ok(())
    }
}
struct AttemptGuard<'a> {
    cutover: Option<&'a mut NativeCutover>,
    request: Option<state::Request<'a>>,
}
impl Drop for AttemptGuard<'_> {
    fn drop(&mut self) {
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
        let cutover = self.cutover.take().ok_or(AdmissionError::Refused)?;
        Ok(Evidence {
            cutover,
            lifecycle,
            profile,
            hash,
            budget,
            service_attempt,
        })
    }
}
pub(crate) struct Evidence<'a> {
    cutover: &'a mut NativeCutover,
    lifecycle: state::Bound<'a>,
    profile: AdmissionBlocked<'a>,
    hash: Hash,
    budget: AttemptBudget,
    service_attempt: u64,
}
impl Drop for Evidence<'_> {
    fn drop(&mut self) {
        self.cutover.transport_fault();
    }
}
impl Evidence<'_> {
    fn check(&self) -> Result<(), AdmissionError> {
        self.budget.check().map_err(budget_error)?;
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
