//! Exclusive one-shot original connection/request custody, not authentication.
use crate::{
    CandidateError,
    json::JsonLimits,
    profile::{ParsedProfile, ProfileAction, ProfileProperty, parse_profile},
};
use core::marker::PhantomData;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingError {
    Name,
    Deadline,
    Exhausted,
    Candidate(CandidateError),
}
struct Identity;
/// Exclusive request and result borrows prevent reconnect or overlapping start.
/// These compile-fail fixtures use original synthetic input, not a live service.
///
/// ```compile_fail
/// use ironleaf_auth_json_candidate::binding::ConnectionOwner;
/// use std::time::{Duration, Instant};
/// let mut owner = ConnectionOwner::new();
/// let Ok(request) = owner.start("First", Instant::now() + Duration::from_secs(2)) else { return; };
/// let _ = owner.reconnect();
/// let _ = request.attempt();
/// ```
///
/// ```compile_fail
/// use ironleaf_auth_json_candidate::{binding::ConnectionOwner, json::JsonLimits};
/// use std::time::{Duration, Instant};
/// let mut owner = ConnectionOwner::new();
/// let Ok(request) = owner.start("First", Instant::now() + Duration::from_secs(2)) else { return; };
/// let body = br#"{"id":"00000000-0000-0000-0000-000000000000","properties":null,"profileActions":[]}"#;
/// let Ok(bound) = request.finish(body, JsonLimits::default()) else { return; };
/// let _ = owner.start("Second", Instant::now() + Duration::from_secs(2));
/// let _ = bound.uuid();
/// ```
pub struct ConnectionOwner {
    identity: Identity,
    generation: u64,
    attempt: u64,
    _thread: PhantomData<Rc<()>>,
}
impl core::fmt::Debug for ConnectionOwner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ConnectionOwner { content: [redacted] }")
    }
}
impl Default for ConnectionOwner {
    fn default() -> Self {
        Self::new()
    }
}
impl ConnectionOwner {
    pub fn new() -> Self {
        Self {
            identity: Identity,
            generation: 1,
            attempt: 0,
            _thread: PhantomData,
        }
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn attempts(&self) -> u64 {
        self.attempt
    }
    /// Rust exclusive custody requires outstanding requests/results to be dropped
    /// before reconnect/reset. No caller-supplied numeric connection identity.
    pub fn reconnect(&mut self) -> Result<(), BindingError> {
        let next = self
            .generation
            .checked_add(1)
            .ok_or(BindingError::Exhausted)?;
        self.generation = next;
        self.attempt = 0;
        Ok(())
    }
    pub fn start(&mut self, name: &str, deadline: Instant) -> Result<Request<'_>, BindingError> {
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > Duration::from_secs(10) {
            return Err(BindingError::Deadline);
        }
        if name.is_empty() || name.len() > 48 || name.encode_utf16().count() > 16 {
            return Err(BindingError::Name);
        }
        let attempt = self.attempt.checked_add(1).ok_or(BindingError::Exhausted)?;
        let mut requested_name = [0; 48];
        requested_name[..name.len()].copy_from_slice(name.as_bytes());
        self.attempt = attempt;
        Ok(Request {
            owner: self,
            name: requested_name,
            name_len: name.len(),
            deadline,
        })
    }
}
/// Private exclusive owner identity is the borrow itself, not a serialized token.
/// Starting burns one attempt; dropping or refusing this non-Clone guard never
/// makes that attempt reusable. No HTTP request or response provenance follows.
#[must_use = "finish once or cancel by dropping the burned request"]
pub struct Request<'a> {
    owner: &'a mut ConnectionOwner,
    name: [u8; 48],
    name_len: usize,
    deadline: Instant,
}
impl Request<'_> {
    pub fn attempt(&self) -> u64 {
        self.owner.attempt
    }
    pub fn generation(&self) -> u64 {
        self.owner.generation
    }
}
pub struct BoundProfile<'a> {
    owner: &'a ConnectionOwner,
    profile: ParsedProfile,
    name: [u8; 48],
    name_len: usize,
    deadline: Instant,
}
impl core::fmt::Debug for BoundProfile<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("BoundProfile { content: [redacted] }")
    }
}
impl<'a> Request<'a> {
    /// Checks the same absolute deadline before and after bounded parsing. The
    /// returned candidate retains an immutable connection borrow; no consumer
    /// can reset/reconnect this owner until that result is dropped.
    pub fn finish(
        self,
        input: &[u8],
        limits: JsonLimits,
    ) -> Result<BoundProfile<'a>, BindingError> {
        if Instant::now() >= self.deadline {
            return Err(BindingError::Deadline);
        }
        let profile = parse_profile(input, limits).map_err(BindingError::Candidate)?;
        // Original exact-case policy, not inferred Authlib matching semantics.
        // Missing name supplies no returned-name attestation or fallback.
        if let Some(returned) = profile.returned_name() {
            let requested = core::str::from_utf8(&self.name[..self.name_len])
                .map_err(|_| BindingError::Name)?;
            if returned != requested {
                return Err(BindingError::Name);
            }
        }
        if Instant::now() >= self.deadline {
            return Err(BindingError::Deadline);
        }
        Ok(BoundProfile {
            owner: self.owner,
            profile,
            name: self.name,
            name_len: self.name_len,
            deadline: self.deadline,
        })
    }
}
impl BoundProfile<'_> {
    fn current(&self) -> Result<(), BindingError> {
        let _identity = &self.owner.identity;
        if Instant::now() >= self.deadline {
            return Err(BindingError::Deadline);
        }
        Ok(())
    }
    pub fn uuid(&self) -> Result<[u8; 16], BindingError> {
        self.current()?;
        Ok(self.profile.uuid())
    }
    pub fn requested_name(&self) -> Result<&str, BindingError> {
        self.current()?;
        core::str::from_utf8(&self.name[..self.name_len]).map_err(|_| BindingError::Name)
    }
    pub fn properties(&self) -> Result<&[ProfileProperty], BindingError> {
        self.current()?;
        Ok(self.profile.properties())
    }
    pub fn actions(&self) -> Result<&[ProfileAction], BindingError> {
        self.current()?;
        Ok(self.profile.actions())
    }
    pub fn returned_name(&self) -> Result<Option<&str>, BindingError> {
        self.current()?;
        Ok(self.profile.returned_name())
    }
    pub fn generation(&self) -> u64 {
        self.owner.generation
    }
    pub fn attempt(&self) -> u64 {
        self.owner.attempt
    }
}

/// Session-scoped syntactic custody. This is not authentication, HTTP work
/// completion, cleanup evidence, or admission authority. Only a sealed actual
/// wrapper may pair this move with success-only completion and a deadline
/// declared before authentication. The original owner borrow remains live.
///
/// ```compile_fail
/// use ironleaf_auth_json_candidate::binding::SessionBoundProfile;
/// let _ = SessionBoundProfile { owner: (), profile: () };
/// ```
///
/// ```compile_fail
/// use ironleaf_auth_json_candidate::{binding::ConnectionOwner, json::JsonLimits};
/// use std::time::{Duration, Instant};
/// let mut owner = ConnectionOwner::new();
/// let Ok(request) = owner.start("First", Instant::now() + Duration::from_secs(2)) else { return; };
/// let body = br#"{"id":"00000000-0000-0000-0000-000000000000","properties":null,"profileActions":[]}"#;
/// let Ok(bound) = request.finish(body, JsonLimits::default()) else { return; };
/// let Ok(session) = bound.into_session(Instant::now() + Duration::from_secs(3)) else { return; };
/// let _ = owner.reconnect();
/// let _ = session.uuid();
/// ```
///
/// ```compile_fail
/// use ironleaf_auth_json_candidate::{binding::ConnectionOwner, json::JsonLimits};
/// use std::time::{Duration, Instant};
/// let mut owner = ConnectionOwner::new();
/// let Ok(request) = owner.start("First", Instant::now() + Duration::from_secs(2)) else { return; };
/// let body = br#"{"id":"00000000-0000-0000-0000-000000000000","properties":null,"profileActions":[]}"#;
/// let Ok(bound) = request.finish(body, JsonLimits::default()) else { return; };
/// let _ = bound.into_session(Instant::now() + Duration::from_secs(3));
/// let _ = bound.uuid();
/// ```
pub struct SessionBoundProfile<'a> {
    owner: &'a ConnectionOwner,
    profile: ParsedProfile,
    name: [u8; 48],
    name_len: usize,
    auth_deadline: Instant,
    whole_deadline: Instant,
}
impl core::fmt::Debug for SessionBoundProfile<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SessionBoundProfile { content: [redacted] }")
    }
}
impl<'a> BoundProfile<'a> {
    /// Consumes the syntax guard while its original authentication deadline is
    /// fresh. Moves the parsed profile and owner borrow without reconstructing
    /// either from UUIDs or strings. The 30-second guard prevents accidental
    /// unbounded use; callers must supply their predeclared whole deadline,
    /// never create a new now-plus-duration play budget here.
    pub fn into_session(
        self,
        whole_deadline: Instant,
    ) -> Result<SessionBoundProfile<'a>, BindingError> {
        self.into_session_with_policy(
            whole_deadline,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )
    }
    pub fn into_session_with_policy(
        self,
        whole_deadline: Instant,
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<SessionBoundProfile<'a>, BindingError> {
        self.current()?;
        let now = Instant::now();
        if whole_deadline <= now
            || whole_deadline.duration_since(now) > Duration::from_secs(policy.whole_seconds())
        {
            return Err(BindingError::Deadline);
        }
        // Recheck original freshness immediately before committing the move.
        self.current()?;
        Ok(SessionBoundProfile {
            owner: self.owner,
            profile: self.profile,
            name: self.name,
            name_len: self.name_len,
            auth_deadline: self.deadline,
            whole_deadline,
        })
    }
}
impl SessionBoundProfile<'_> {
    fn current(&self) -> Result<(), BindingError> {
        let _identity = &self.owner.identity;
        if Instant::now() >= self.whole_deadline {
            return Err(BindingError::Deadline);
        }
        Ok(())
    }
    pub fn uuid(&self) -> Result<[u8; 16], BindingError> {
        self.current()?;
        Ok(self.profile.uuid())
    }
    pub fn requested_name(&self) -> Result<&str, BindingError> {
        self.current()?;
        core::str::from_utf8(&self.name[..self.name_len]).map_err(|_| BindingError::Name)
    }
    pub fn properties(&self) -> Result<&[ProfileProperty], BindingError> {
        self.current()?;
        Ok(self.profile.properties())
    }
    pub fn actions(&self) -> Result<&[ProfileAction], BindingError> {
        self.current()?;
        Ok(self.profile.actions())
    }
    pub fn returned_name(&self) -> Result<Option<&str>, BindingError> {
        self.current()?;
        Ok(self.profile.returned_name())
    }
    pub fn generation(&self) -> u64 {
        self.owner.generation
    }
    pub fn attempt(&self) -> u64 {
        self.owner.attempt
    }
    /// Immutable original authentication deadline, retained only for audit.
    pub fn auth_deadline(&self) -> Instant {
        self.auth_deadline
    }
    pub fn whole_deadline(&self) -> Instant {
        self.whole_deadline
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_counter_exhaustion_and_expiry_preserve_owner() -> Result<(), BindingError> {
        let mut owner = ConnectionOwner::new();
        owner.attempt = u64::MAX;
        let deadline = Instant::now() + Duration::from_secs(2);
        assert!(matches!(
            owner.start("First", deadline),
            Err(BindingError::Exhausted)
        ));
        assert_eq!(owner.attempts(), u64::MAX);
        owner.generation = u64::MAX;
        assert_eq!(owner.reconnect(), Err(BindingError::Exhausted));
        assert_eq!(owner.generation(), u64::MAX);
        let mut owner = ConnectionOwner::new();
        let mut request = owner.start("First", Instant::now() + Duration::from_secs(2))?;
        request.deadline = Instant::now();
        assert!(matches!(
            request.finish(b"{}", JsonLimits::default()),
            Err(BindingError::Deadline)
        ));
        assert_eq!(owner.attempts(), 1);
        let input = br#"{"id":"00000000-0000-0000-0000-000000000000","properties":null,"profileActions":[]}"#;
        {
            let request = owner.start("First", Instant::now() + Duration::from_secs(2))?;
            let mut result = request.finish(input, JsonLimits::default())?;
            result.deadline = Instant::now();
            assert_eq!(result.uuid(), Err(BindingError::Deadline));
            assert_eq!(result.requested_name(), Err(BindingError::Deadline));
            assert!(matches!(result.properties(), Err(BindingError::Deadline)));
            assert_eq!(result.actions(), Err(BindingError::Deadline));
            assert_eq!(result.returned_name(), Err(BindingError::Deadline));
        }
        assert_eq!(owner.attempts(), 2);
        Ok(())
    }
    #[test]
    fn railway_profile_keeps_original_lineage_and_finite_absolute_deadline()
    -> Result<(), BindingError> {
        let mut owner = ConnectionOwner::new();
        let now = Instant::now();
        let auth = now + Duration::from_secs(5);
        let whole = now + Duration::from_secs(78);
        let input=br#"{"id":"00000000-0000-0000-0000-000000000000","name":"First","properties":null,"profileActions":[]}"#;
        let bound = owner
            .start("First", auth)?
            .finish(input, JsonLimits::default())?;
        let session = bound
            .into_session_with_policy(whole, ironleaf_session_policy::SessionPolicy::Railway60)?;
        assert_eq!(session.auth_deadline(), auth);
        assert_eq!(session.whole_deadline(), whole);
        assert_eq!((session.generation(), session.attempt()), (1, 1));
        assert_eq!(session.requested_name()?, "First");
        drop(session);
        let bound = owner
            .start("First", auth)?
            .finish(input, JsonLimits::default())?;
        assert!(
            bound
                .into_session_with_policy(
                    now + Duration::from_secs(79),
                    ironleaf_session_policy::SessionPolicy::Railway60
                )
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn session_move_retains_identity_data_and_absolute_deadlines() -> Result<(), BindingError> {
        let mut owner = ConnectionOwner::new();
        let owner_pointer = core::ptr::from_ref(&owner);
        let auth_deadline = Instant::now() + Duration::from_secs(2);
        let whole_deadline = Instant::now() + Duration::from_secs(4);
        let input = br#"{"id":"00000000-0000-0000-0000-000000000000","name":"First","properties":null,"profileActions":[]}"#;
        let bound = owner
            .start("First", auth_deadline)?
            .finish(input, JsonLimits::default())?;
        let session = bound.into_session(whole_deadline)?;
        assert!(core::ptr::eq(session.owner, owner_pointer));
        assert_eq!(session.auth_deadline(), auth_deadline);
        assert_eq!(session.whole_deadline(), whole_deadline);
        assert_eq!(session.uuid()?, [0; 16]);
        assert_eq!(session.requested_name()?, "First");
        assert_eq!(session.returned_name()?, Some("First"));
        assert!(session.properties()?.is_empty());
        assert!(session.actions()?.is_empty());
        assert_eq!((session.generation(), session.attempt()), (1, 1));
        drop(session);
        owner.reconnect()?;
        assert_eq!((owner.generation(), owner.attempts()), (2, 0));
        Ok(())
    }
    #[test]
    fn session_move_refuses_stale_auth_or_invalid_whole_deadline() -> Result<(), BindingError> {
        let input = br#"{"id":"00000000-0000-0000-0000-000000000000","properties":null,"profileActions":[]}"#;
        let mut owner = ConnectionOwner::new();
        for invalid in [Instant::now(), Instant::now() + Duration::from_secs(31)] {
            let bound = owner
                .start("First", Instant::now() + Duration::from_secs(2))?
                .finish(input, JsonLimits::default())?;
            assert!(matches!(
                bound.into_session(invalid),
                Err(BindingError::Deadline)
            ));
        }
        let mut bound = owner
            .start("First", Instant::now() + Duration::from_secs(2))?
            .finish(input, JsonLimits::default())?;
        bound.deadline = Instant::now();
        assert!(matches!(
            bound.into_session(Instant::now() + Duration::from_secs(4)),
            Err(BindingError::Deadline)
        ));
        assert_eq!(owner.attempts(), 3);
        Ok(())
    }
    #[test]
    fn session_access_uses_whole_deadline_and_retains_auth_audit() -> Result<(), BindingError> {
        let input = br#"{"id":"00000000-0000-0000-0000-000000000000","properties":null,"profileActions":[]}"#;
        let mut owner = ConnectionOwner::new();
        let bound = owner
            .start("First", Instant::now() + Duration::from_secs(2))?
            .finish(input, JsonLimits::default())?;
        let mut session = bound.into_session(Instant::now() + Duration::from_secs(4))?;
        // Deterministic private fixture represents elapsed auth time after move.
        // There is no production mutation API for either absolute deadline.
        session.auth_deadline = Instant::now();
        assert_eq!(session.uuid()?, [0; 16]);
        assert_eq!(session.requested_name()?, "First");
        session.whole_deadline = Instant::now();
        assert_eq!(session.uuid(), Err(BindingError::Deadline));
        assert_eq!(session.requested_name(), Err(BindingError::Deadline));
        assert!(matches!(session.properties(), Err(BindingError::Deadline)));
        assert_eq!(session.actions(), Err(BindingError::Deadline));
        assert_eq!(session.returned_name(), Err(BindingError::Deadline));
        Ok(())
    }
}
