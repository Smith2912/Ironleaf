//! Original sealed service-response custody candidate. Admission stays blocked.
#![forbid(unsafe_code)]
use ironleaf_auth_json_candidate::{
    CandidateError,
    binding::{BindingError, BoundProfile, ConnectionOwner},
    profile::{ProfileAction, ProfileProperty},
};
#[cfg(any(test, feature = "http"))]
use ironleaf_auth_json_candidate::{
    binding::Request,
    discovery::{SelectedVerify, parse_discovery},
    json::JsonLimits,
};
#[cfg(feature = "http")]
use ironleaf_http_candidate::transport::{
    AttemptBudget, Cancellation, CandidateTransport, UntrustedBody,
};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceError {
    Input,
    Binding(BindingError),
    Candidate(CandidateError),
    Transport,
    Expired,
    Cancelled,
    Mismatch,
    Refused,
    State,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionBlock {
    QualificationIncomplete,
}
/// Attach exactly one owner to the actual connection. No numeric identity,
/// caller-asserted response constructor or production admission consumer exists.
///
/// ```compile_fail
/// use ironleaf_session_service_candidate::ServiceOwner;
/// let owner = ServiceOwner { connection: Default::default() };
/// ```
pub struct ServiceOwner {
    connection: ConnectionOwner,
}
impl Default for ServiceOwner {
    fn default() -> Self {
        Self::new()
    }
}
impl ServiceOwner {
    pub fn new() -> Self {
        Self {
            connection: ConnectionOwner::new(),
        }
    }
    pub fn attempts(&self) -> u64 {
        self.connection.attempts()
    }
    pub fn generation(&self) -> u64 {
        self.connection.generation()
    }
    pub fn reconnect(&mut self) -> Result<(), ServiceError> {
        self.connection.reconnect().map_err(ServiceError::Binding)
    }
    #[cfg(any(test, feature = "http"))]
    fn begin(
        &mut self,
        name: &str,
        signed_hash: &str,
        deadline: Instant,
    ) -> Result<Attempt<'_>, ServiceError> {
        let values = Values::new(name, signed_hash)?;
        let request = self
            .connection
            .start(name, deadline)
            .map_err(ServiceError::Binding)?;
        let stamp = Stamp {
            generation: request.generation(),
            attempt: request.attempt(),
            values,
        };
        Ok(Attempt {
            request: Some(request),
            stamp,
            deadline,
            discovery: None,
            verify: None,
            selected: None,
        })
    }
    /// Only this actual transport path can construct a public candidate. Values
    /// bind the request; they attest neither native digest computation nor identity.
    /// Dropping this future cancels local custody, not necessarily actual DNS/NSS.
    ///
    /// ```compile_fail
    /// use ironleaf_session_service_candidate::ServiceOwner;
    /// use ironleaf_http_candidate::transport::Cancellation;
    /// use std::time::{Duration, Instant};
    /// let mut owner = ServiceOwner::new();
    /// let future = owner.obtain_candidate("First", "0", Instant::now() + Duration::from_secs(2), Cancellation::default());
    /// let _ = owner.reconnect();
    /// let _retained = std::hint::black_box(future);
    /// ```
    #[cfg(feature = "http")]
    pub async fn obtain_candidate(
        &mut self,
        name: &str,
        signed_hash: &str,
        deadline: Instant,
        cancellation: Cancellation,
    ) -> Result<AdmissionBlocked<'_>, ServiceError> {
        let budget =
            AttemptBudget::new(deadline, cancellation).map_err(|_| ServiceError::Transport)?;
        let mut attempt = self.begin(name, signed_hash, deadline)?;
        attempt.check()?;
        budget.check().map_err(|_| ServiceError::Transport)?;
        let transport = CandidateTransport::new().map_err(|_| ServiceError::Transport)?;
        attempt.check()?;
        let discovery = transport
            .discovery_candidate(&budget)
            .await
            .map_err(|_| ServiceError::Transport);
        attempt.check()?;
        let discovery = discovery?;
        attempt.accept_discovery(Body {
            content: Content::Http(discovery),
            stamp: attempt.stamp,
            role: Role::Discovery,
        })?;
        let selected = attempt.selected.as_ref().ok_or(ServiceError::State)?;
        let destination = ironleaf_http_candidate::auth_destination::validate_selection(
            "prod",
            "minecraft",
            selected.uri(),
        )
        .map_err(|_| ServiceError::State)?;
        attempt.check()?;
        let verify = transport
            .verification_candidate(
                &destination,
                attempt.stamp.values.name()?,
                attempt.stamp.values.hash()?,
                None,
                &budget,
            )
            .await
            .map_err(|_| ServiceError::Transport);
        attempt.check()?;
        let verify = verify?;
        attempt.accept_verify(Body {
            content: Content::Http(verify),
            stamp: attempt.stamp,
            role: Role::Verify,
        })?;
        attempt.finish()
    }
}
impl core::fmt::Debug for ServiceOwner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ServiceOwner { content: [redacted] }")
    }
}
/// A sealed syntactic profile candidate whose admission is ALWAYS blocked.
/// UUID/name copies or borrows do not carry authentication or lasting freshness.
///
/// ```compile_fail
/// use ironleaf_session_service_candidate::AdmissionBlocked;
/// fn forge(existing: AdmissionBlocked<'_>) {
///     let _candidate = AdmissionBlocked { ..existing };
/// }
/// ```
pub struct AdmissionBlocked<'a> {
    profile: BoundProfile<'a>,
    receipt: Receipt,
}
impl AdmissionBlocked<'_> {
    pub fn admission(&self) -> AdmissionBlock {
        AdmissionBlock::QualificationIncomplete
    }
    pub fn candidate_uuid(&self) -> Result<[u8; 16], ServiceError> {
        self.receipt.check()?;
        self.profile.uuid().map_err(ServiceError::Binding)
    }
    pub fn requested_name(&self) -> Result<&str, ServiceError> {
        self.receipt.check()?;
        self.profile.requested_name().map_err(ServiceError::Binding)
    }
    pub fn generation(&self) -> Result<u64, ServiceError> {
        self.receipt.check()?;
        self.profile.uuid().map_err(ServiceError::Binding)?;
        Ok(self.profile.generation())
    }
    pub fn attempt(&self) -> Result<u64, ServiceError> {
        self.receipt.check()?;
        self.profile.uuid().map_err(ServiceError::Binding)?;
        Ok(self.profile.attempt())
    }
    pub fn properties(&self) -> Result<&[ProfileProperty], ServiceError> {
        self.receipt.check()?;
        self.profile.properties().map_err(ServiceError::Binding)
    }
    pub fn actions(&self) -> Result<&[ProfileAction], ServiceError> {
        self.receipt.check()?;
        self.profile.actions().map_err(ServiceError::Binding)
    }
    pub fn returned_name(&self) -> Result<Option<&str>, ServiceError> {
        self.receipt.check()?;
        self.profile.returned_name().map_err(ServiceError::Binding)
    }
    /// Explicit consuming discard; no receipt/provenance bytes are exported.
    pub fn discard(self) {}
}
impl core::fmt::Debug for AdmissionBlocked<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("AdmissionBlocked { content: [redacted] }")
    }
}
struct Receipt {
    deadline: Instant,
    bodies: [Body; 2],
}
impl Receipt {
    fn check(&self) -> Result<(), ServiceError> {
        if Instant::now() >= self.deadline {
            return Err(ServiceError::Expired);
        }
        for body in &self.bodies {
            body.bytes()?;
        }
        if Instant::now() >= self.deadline {
            return Err(ServiceError::Expired);
        }
        Ok(())
    }
}
#[cfg(any(test, feature = "http"))]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Values {
    name: [u8; 48],
    name_len: usize,
    hash: [u8; 41],
    hash_len: usize,
}
#[cfg(any(test, feature = "http"))]
impl Values {
    fn new(name: &str, hash: &str) -> Result<Self, ServiceError> {
        if name.is_empty()
            || name.len() > 48
            || name.encode_utf16().count() > 16
            || hash.is_empty()
            || hash.len() > 41
        {
            return Err(ServiceError::Input);
        }
        let digits = hash.strip_prefix('-').unwrap_or(hash);
        if digits.is_empty()
            || digits.len() > 40
            || !digits
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || (digits.starts_with('0') && hash != "0")
        {
            return Err(ServiceError::Input);
        }
        let mut values = Self {
            name: [0; 48],
            name_len: name.len(),
            hash: [0; 41],
            hash_len: hash.len(),
        };
        values.name[..name.len()].copy_from_slice(name.as_bytes());
        values.hash[..hash.len()].copy_from_slice(hash.as_bytes());
        Ok(values)
    }
    #[cfg(feature = "http")]
    fn name(&self) -> Result<&str, ServiceError> {
        core::str::from_utf8(&self.name[..self.name_len]).map_err(|_| ServiceError::Input)
    }
    #[cfg(feature = "http")]
    fn hash(&self) -> Result<&str, ServiceError> {
        core::str::from_utf8(&self.hash[..self.hash_len]).map_err(|_| ServiceError::Input)
    }
}
#[cfg(any(test, feature = "http"))]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    generation: u64,
    attempt: u64,
    values: Values,
}
#[cfg(any(test, feature = "http"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Discovery,
    Verify,
}
struct Body {
    content: Content,
    #[cfg(any(test, feature = "http"))]
    stamp: Stamp,
    #[cfg(any(test, feature = "http"))]
    role: Role,
}
enum Content {
    #[cfg(feature = "http")]
    Http(UntrustedBody),
    #[cfg(test)]
    Mock(MockBody),
}
impl Body {
    fn bytes(&self) -> Result<&[u8], ServiceError> {
        #[cfg(not(any(test, feature = "http")))]
        {
            match self.content {}
        }
        #[cfg(any(test, feature = "http"))]
        match &self.content {
            #[cfg(feature = "http")]
            Content::Http(body) => body.as_bytes().map_err(|_| ServiceError::Transport),
            #[cfg(test)]
            Content::Mock(body) => {
                if body.cancelled.get() {
                    return Err(ServiceError::Cancelled);
                }
                if Instant::now() >= body.deadline {
                    return Err(ServiceError::Expired);
                }
                Ok(&body.bytes)
            }
        }
    }
}
#[cfg(any(test, feature = "http"))]
struct Attempt<'a> {
    request: Option<Request<'a>>,
    stamp: Stamp,
    deadline: Instant,
    discovery: Option<Body>,
    verify: Option<Body>,
    selected: Option<SelectedVerify>,
}
#[cfg(any(test, feature = "http"))]
impl<'a> Attempt<'a> {
    fn check(&self) -> Result<(), ServiceError> {
        if Instant::now() >= self.deadline {
            return Err(ServiceError::Expired);
        }
        if let Some(body) = &self.discovery {
            body.bytes()?;
        }
        if let Some(body) = &self.verify {
            body.bytes()?;
        }
        if Instant::now() >= self.deadline {
            return Err(ServiceError::Expired);
        }
        Ok(())
    }
    fn match_body(&self, body: &Body, role: Role) -> Result<(), ServiceError> {
        if body.role != role || body.stamp != self.stamp {
            return Err(ServiceError::Mismatch);
        }
        body.bytes()?;
        Ok(())
    }
    fn accept_discovery(&mut self, body: Body) -> Result<(), ServiceError> {
        if self.request.is_none() || self.discovery.is_some() {
            return Err(ServiceError::Refused);
        }
        self.check()?;
        self.match_body(&body, Role::Discovery)?;
        let parsed = parse_discovery(body.bytes()?, JsonLimits::default());
        body.bytes()?;
        self.check()?;
        self.selected = Some(parsed.map_err(ServiceError::Candidate)?);
        self.discovery = Some(body);
        Ok(())
    }
    fn accept_verify(&mut self, body: Body) -> Result<(), ServiceError> {
        if self.request.is_none() || self.verify.is_some() {
            return Err(ServiceError::Refused);
        }
        if self.selected.is_none() || self.discovery.is_none() {
            return Err(ServiceError::State);
        }
        self.check()?;
        self.match_body(&body, Role::Verify)?;
        self.verify = Some(body);
        Ok(())
    }
    fn finish(&mut self) -> Result<AdmissionBlocked<'a>, ServiceError> {
        if self.request.is_none() {
            return Err(ServiceError::Refused);
        }
        self.check()?;
        let body = self.verify.as_ref().ok_or(ServiceError::State)?;
        let request = self.request.take().ok_or(ServiceError::Refused)?;
        let parsed = request.finish(body.bytes()?, JsonLimits::default());
        self.check()?;
        let profile = parsed.map_err(ServiceError::Binding)?;
        if profile.attempt() != self.stamp.attempt || profile.generation() != self.stamp.generation
        {
            return Err(ServiceError::Mismatch);
        }
        let discovery = self.discovery.take().ok_or(ServiceError::State)?;
        let verify = self.verify.take().ok_or(ServiceError::State)?;
        Ok(AdmissionBlocked {
            profile,
            receipt: Receipt {
                deadline: self.deadline,
                bodies: [discovery, verify],
            },
        })
    }
}
#[cfg(test)]
struct MockBody {
    bytes: Vec<u8>,
    deadline: Instant,
    cancelled: std::rc::Rc<std::cell::Cell<bool>>,
    held: std::rc::Rc<std::cell::Cell<usize>>,
}
#[cfg(test)]
impl Drop for MockBody {
    fn drop(&mut self) {
        self.held.set(self.held.get() - 1);
    }
}
#[cfg(test)]
mod tests;
