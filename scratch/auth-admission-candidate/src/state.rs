//! Private original composition lifecycle, not an identity/authentication verdict.
//! Exactly one burned composition attempt per generation is original strict policy.
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateError {
    CryptoNotReady,
    InvalidDeadline,
    AlreadyUsed,
    Exhausted,
    Expired,
}
impl core::fmt::Display for StateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for StateError {}

pub(crate) struct Lifecycle {
    generation: u64,
    attempt: u64,
    used: bool,
}
impl Lifecycle {
    pub(crate) fn new() -> Self {
        Self {
            generation: 1,
            attempt: 0,
            used: false,
        }
    }
    /// `crypto_ready` is an assertion supplied only by the private actual bridge.
    /// This module performs no crypto operation and supplies no crypto proof.
    /// All preflight failures preserve lifecycle state. A successful start burns
    /// one attempt before any await, and cancellation/drop cannot restore it.
    pub(crate) fn begin(
        &mut self,
        crypto_ready: bool,
        deadline: Instant,
    ) -> Result<Request<'_>, StateError> {
        if !crypto_ready {
            return Err(StateError::CryptoNotReady);
        }
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > Duration::from_secs(10) {
            return Err(StateError::InvalidDeadline);
        }
        if self.used {
            return Err(StateError::AlreadyUsed);
        }
        let attempt = self.attempt.checked_add(1).ok_or(StateError::Exhausted)?;
        self.attempt = attempt;
        self.used = true;
        Ok(Request {
            owner: self,
            deadline,
        })
    }
    /// Root must independently preflight a fresh crypto owner/service reset
    /// BEFORE committing reconnect. This checked number is metadata, not a token.
    /// Refuse when either counter leaves no usable next composition attempt.
    #[cfg(test)]
    pub(crate) fn preflight_reconnect(&self) -> Result<u64, StateError> {
        if self.attempt == u64::MAX {
            return Err(StateError::Exhausted);
        }
        self.generation.checked_add(1).ok_or(StateError::Exhausted)
    }
    #[cfg(test)]
    pub(crate) fn reconnect(&mut self) -> Result<(), StateError> {
        let generation = self.preflight_reconnect()?;
        self.generation = generation;
        self.used = false;
        Ok(())
    }
}
/// Exclusive private guard. No Clone, copied connection ID or identity input.
/// Dropping this guard releases the borrow while keeping the start burned.
#[must_use = "finish once or discard the already burned request"]
pub(crate) struct Request<'a> {
    owner: &'a mut Lifecycle,
    deadline: Instant,
}
impl Request<'_> {
    pub(crate) fn generation(&self) -> u64 {
        self.owner.generation
    }
    pub(crate) fn attempt(&self) -> u64 {
        self.owner.attempt
    }
    pub(crate) fn check(&self) -> Result<(), StateError> {
        if Instant::now() >= self.deadline {
            Err(StateError::Expired)
        } else {
            Ok(())
        }
    }
}
impl<'a> Request<'a> {
    /// Deadline/one-use lifecycle only. The private bridge must separately prove
    /// actual response, crypto, connection and control-write correspondence.
    pub(crate) fn finish(self) -> Result<Bound<'a>, StateError> {
        self.check()?;
        Ok(Bound {
            owner: self.owner,
            deadline: self.deadline,
        })
    }
}
/// Original borrowed lifecycle metadata; NEVER an admission capability. Borrow
/// checking prevents using it across owner mutation. Escaped numbers/deadlines
/// carry no lasting freshness, authority or cryptographic proof.
pub(crate) struct Bound<'a> {
    owner: &'a Lifecycle,
    deadline: Instant,
}
impl Bound<'_> {
    pub(crate) fn check(&self) -> Result<(), StateError> {
        if Instant::now() >= self.deadline {
            Err(StateError::Expired)
        } else {
            Ok(())
        }
    }
    pub(crate) fn generation(&self) -> Result<u64, StateError> {
        self.check()?;
        Ok(self.owner.generation)
    }
    pub(crate) fn attempt(&self) -> Result<u64, StateError> {
        self.check()?;
        Ok(self.owner.attempt)
    }
    pub(crate) fn deadline(&self) -> Result<Instant, StateError> {
        self.check()?;
        Ok(self.deadline)
    }
}

/// Consuming lifecycle metadata transfer only; actual sealed service/cipher
/// completion must be established by the composition owner separately.
pub(crate) struct SessionBound<'a> {
    owner: &'a Lifecycle,
    auth_deadline: Instant,
    whole_deadline: Instant,
}
impl<'a> Bound<'a> {
    #[cfg(test)]
    pub(crate) fn into_session(
        self,
        whole_deadline: Instant,
    ) -> Result<SessionBound<'a>, StateError> {
        self.into_session_with_policy(
            whole_deadline,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )
    }
    pub(crate) fn into_session_with_policy(
        self,
        whole_deadline: Instant,
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<SessionBound<'a>, StateError> {
        self.check()?;
        let now = Instant::now();
        if whole_deadline < self.deadline
            || whole_deadline <= now
            || whole_deadline.duration_since(now) > Duration::from_secs(policy.whole_seconds())
        {
            return Err(StateError::InvalidDeadline);
        }
        Ok(SessionBound {
            owner: self.owner,
            auth_deadline: self.deadline,
            whole_deadline,
        })
    }
}
impl SessionBound<'_> {
    pub(crate) fn check(&self) -> Result<(), StateError> {
        if Instant::now() >= self.whole_deadline {
            Err(StateError::Expired)
        } else {
            Ok(())
        }
    }
    pub(crate) fn generation(&self) -> Result<u64, StateError> {
        self.check()?;
        Ok(self.owner.generation)
    }
    pub(crate) fn attempt(&self) -> Result<u64, StateError> {
        self.check()?;
        Ok(self.owner.attempt)
    }
    pub(crate) fn auth_deadline(&self) -> Instant {
        self.auth_deadline
    }
    pub(crate) fn deadline(&self) -> Instant {
        self.whole_deadline
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
