//! Original private composition candidate; production admission remains closed.
#![forbid(unsafe_code)]
#[cfg(feature = "native-http")]
mod actual;
#[cfg(test)]
mod handoff;
#[cfg(any(test, feature = "native-http"))]
mod intro;
#[cfg(any(test, feature = "native-http"))]
mod listener_session;
#[cfg(test)]
mod policy;
#[cfg(any(test, feature = "native-http"))]
mod socket;
#[cfg(any(test, feature = "native-http"))]
mod state;
#[cfg(feature = "native-http")]
pub use actual::{
    BoundedSessionOwner, ConnectionAdmissionOwner, ListenerSessionOwner, NativeCloseError,
    NativeCloseReceipt, NativeLeaseRetirementError, NativeSessionIdentity, PendingSocketLogin,
    RetainedAuthStatus, RetainedAuthTransition, RetainedPendingSetupFailure,
};
#[cfg(feature = "native-http")]
pub use intro::HelloStep;
use ironleaf_auth_json_candidate::profile::{ProfileAction, ProfileProperty};
#[cfg(feature = "native-http")]
pub use socket::SocketStep;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionError {
    Input,
    Expired,
    Cancelled,
    Exhausted,
    Refused,
    Cutover,
    Service,
    Mismatch,
    Socket,
    SocketEof,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionBlock {
    QualificationIncomplete,
}
/// Required external containment policy, not an installed/verified supervisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsLifetimePolicy {
    IsolatedAttemptWorker12SecondsKillAndReap,
}
#[cfg(feature = "native-http")]
type Evidence<'a> = actual::Evidence<'a>;
#[cfg(not(feature = "native-http"))]
struct Evidence<'a> {
    never: std::convert::Infallible,
    _lifetime: core::marker::PhantomData<&'a ()>,
}
/// A sealed, borrowed diagnostic candidate. No identity grant or admission API.
/// Its real constructor derives crypto/service evidence inside one private owner;
/// copied UUID/name/hash inputs and mock providers cannot construct this type.
///
/// ```compile_fail
/// use ironleaf_auth_admission_candidate::AdmissionCandidate;
/// fn forge(existing: AdmissionCandidate<'_>) {
///     let _candidate = AdmissionCandidate { ..existing };
/// }
/// ```
pub struct AdmissionCandidate<'a> {
    evidence: Evidence<'a>,
}
impl core::fmt::Debug for AdmissionCandidate<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("AdmissionCandidate { content: [redacted] }")
    }
}
impl AdmissionCandidate<'_> {
    pub fn admission(&self) -> AdmissionBlock {
        AdmissionBlock::QualificationIncomplete
    }
    pub fn required_dns_policy(&self) -> DnsLifetimePolicy {
        DnsLifetimePolicy::IsolatedAttemptWorker12SecondsKillAndReap
    }
    pub fn candidate_uuid(&self) -> Result<[u8; 16], AdmissionError> {
        #[cfg(feature = "native-http")]
        {
            self.evidence.uuid()
        }
        #[cfg(not(feature = "native-http"))]
        {
            match self.evidence.never {}
        }
    }
    pub fn requested_name(&self) -> Result<&str, AdmissionError> {
        #[cfg(feature = "native-http")]
        {
            self.evidence.name()
        }
        #[cfg(not(feature = "native-http"))]
        {
            match self.evidence.never {}
        }
    }
    pub fn returned_name(&self) -> Result<Option<&str>, AdmissionError> {
        #[cfg(feature = "native-http")]
        {
            self.evidence.returned_name()
        }
        #[cfg(not(feature = "native-http"))]
        {
            match self.evidence.never {}
        }
    }
    pub fn properties(&self) -> Result<&[ProfileProperty], AdmissionError> {
        #[cfg(feature = "native-http")]
        {
            self.evidence.properties()
        }
        #[cfg(not(feature = "native-http"))]
        {
            match self.evidence.never {}
        }
    }
    pub fn actions(&self) -> Result<&[ProfileAction], AdmissionError> {
        #[cfg(feature = "native-http")]
        {
            self.evidence.actions()
        }
        #[cfg(not(feature = "native-http"))]
        {
            match self.evidence.never {}
        }
    }
    pub fn generation(&self) -> Result<u64, AdmissionError> {
        #[cfg(feature = "native-http")]
        {
            self.evidence.generation()
        }
        #[cfg(not(feature = "native-http"))]
        {
            match self.evidence.never {}
        }
    }
    pub fn attempt(&self) -> Result<u64, AdmissionError> {
        #[cfg(feature = "native-http")]
        {
            self.evidence.attempt()
        }
        #[cfg(not(feature = "native-http"))]
        {
            match self.evidence.never {}
        }
    }
    pub fn discard(self) {}
}
