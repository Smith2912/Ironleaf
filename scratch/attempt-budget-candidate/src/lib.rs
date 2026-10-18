//! Original cooperative attempt budget; no tasks, network or admission authority.
#![forbid(unsafe_code)]

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// Persistent monotonic cancellation shared by every subscriber.
#[derive(Clone, Debug)]
pub struct Cancellation {
    sender: watch::Sender<bool>,
}
impl Default for Cancellation {
    fn default() -> Self {
        Self::new()
    }
}
impl Cancellation {
    pub fn new() -> Self {
        let (sender, _) = watch::channel(false);
        Self { sender }
    }
    /// Remains cancelled even when no waiter exists. Wakes all registered waiters.
    pub fn cancel(&self) {
        self.sender.send_replace(true);
    }
    pub fn is_cancelled(&self) -> bool {
        *self.sender.borrow()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetError {
    InvalidDeadline,
    Cancelled,
    Deadline,
}
impl std::fmt::Display for BudgetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for BudgetError {}

/// One absolute host budget, never reset by progress or a new supervised future.
#[derive(Clone, Debug)]
pub struct AttemptBudget {
    deadline: Instant,
    cancellation: Cancellation,
}
impl AttemptBudget {
    pub fn new(deadline: Instant, cancellation: Cancellation) -> Result<Self, BudgetError> {
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > Duration::from_secs(10) {
            return Err(BudgetError::InvalidDeadline);
        }
        Ok(Self {
            deadline,
            cancellation,
        })
    }
    /// Consumes the fresh auth budget, preserving its exact cancellation source.
    /// The sealed actual caller supplies its whole deadline declared before
    /// authentication. No post-authentication now-plus-duration extension.
    pub fn into_session(self, whole_deadline: Instant) -> Result<SessionBudget, BudgetError> {
        self.into_session_with_policy(
            whole_deadline,
            ironleaf_session_policy::SessionPolicy::Diagnostic,
        )
    }
    pub fn into_session_with_policy(
        self,
        whole_deadline: Instant,
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<SessionBudget, BudgetError> {
        self.check()?;
        let now = Instant::now();
        if whole_deadline <= now
            || whole_deadline.duration_since(now) > Duration::from_secs(policy.whole_seconds())
        {
            return Err(BudgetError::InvalidDeadline);
        }
        self.check()?;
        Ok(SessionBudget {
            inner: AttemptBudget {
                deadline: whole_deadline,
                cancellation: self.cancellation,
            },
        })
    }
    /// Cancellation has priority over expiry. Checks actual monotonic time.
    pub fn check(&self) -> Result<(), BudgetError> {
        if self.cancellation.is_cancelled() {
            Err(BudgetError::Cancelled)
        } else if Instant::now() >= self.deadline {
            Err(BudgetError::Deadline)
        } else {
            Ok(())
        }
    }
    pub fn deadline(&self) -> Instant {
        self.deadline
    }
    pub fn remaining(&self) -> Result<Duration, BudgetError> {
        self.check()?;
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(BudgetError::Deadline)
    }
    /// Requires a Tokio runtime with its time driver enabled for admitted work.
    /// Owns `work`: return or dropping this future drops it. This does not stop
    /// detached DNS/NSS/native work or interrupt synchronous work inside a poll.
    /// Readiness is checked again before publishing output; an escaped output
    /// has no continuing freshness. No allocation, scheduling or RSS bound follows.
    pub async fn supervise<F: Future>(&self, work: F) -> Result<F::Output, BudgetError> {
        self.check()?;
        let mut receiver = self.cancellation.sender.subscribe();
        if *receiver.borrow_and_update() {
            return Err(BudgetError::Cancelled);
        }
        let mut changed = pin!(receiver.changed());
        let mut sleep = pin!(tokio::time::sleep_until(tokio::time::Instant::from_std(
            self.deadline
        )));
        let mut work = pin!(work);
        poll_fn(|cx| {
            if let Err(error) = self.check() {
                return Poll::Ready(Err(error));
            }
            // Register cancellation before work can become pending. A change
            // between subscribe/borrow/registration is retained by watch.
            if changed.as_mut().poll(cx).is_ready() {
                return Poll::Ready(Err(BudgetError::Cancelled));
            }
            if sleep.as_mut().poll(cx).is_ready() {
                return Poll::Ready(Err(BudgetError::Deadline));
            }
            match work.as_mut().poll(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(output) => {
                    if let Err(error) = self.check() {
                        return Poll::Ready(Err(error));
                    }
                    if sleep.as_mut().poll(cx).is_ready() {
                        return Poll::Ready(Err(BudgetError::Deadline));
                    }
                    Poll::Ready(Ok(output))
                }
            }
        })
        .await
    }
}

mod sealed {
    pub trait Sealed {}
}
/// Sealed cooperative clock access for socket operations. Implementations only
/// preserve a declared deadline and cancellation; no admission or cleanup
/// authority follows, and detached work is not reaped by supervision.
///
/// ```compile_fail
/// use ironleaf_attempt_budget_candidate::{BudgetClock, BudgetError};
/// use std::{future::Future, time::{Duration, Instant}};
/// struct Forged;
/// impl BudgetClock for Forged {
///     fn check(&self) -> Result<(), BudgetError> { Ok(()) }
///     fn deadline(&self) -> Instant { Instant::now() }
///     fn remaining(&self) -> Result<Duration, BudgetError> { Ok(Duration::from_secs(30)) }
///     async fn supervise<F: Future>(&self, work: F) -> Result<F::Output, BudgetError> { Ok(work.await) }
/// }
/// ```
pub trait BudgetClock: sealed::Sealed {
    fn check(&self) -> Result<(), BudgetError>;
    fn deadline(&self) -> Instant;
    fn remaining(&self) -> Result<Duration, BudgetError>;
    fn supervise<F: Future>(&self, work: F)
    -> impl Future<Output = Result<F::Output, BudgetError>>;
}
impl sealed::Sealed for AttemptBudget {}
impl BudgetClock for AttemptBudget {
    fn check(&self) -> Result<(), BudgetError> {
        AttemptBudget::check(self)
    }
    fn deadline(&self) -> Instant {
        AttemptBudget::deadline(self)
    }
    fn remaining(&self) -> Result<Duration, BudgetError> {
        AttemptBudget::remaining(self)
    }
    async fn supervise<F: Future>(&self, work: F) -> Result<F::Output, BudgetError> {
        AttemptBudget::supervise(self, work).await
    }
}
/// Whole-session cooperative budget with the original cancellation custody.
/// A sealed actual wrapper must supply its absolute deadline declared before
/// authentication. The constructor's 30-second accidental-use guard is not
/// proof of that declaration. No fresh post-authentication duration is allowed.
#[derive(Clone, Debug)]
pub struct SessionBudget {
    inner: AttemptBudget,
}
impl SessionBudget {
    pub fn new(deadline: Instant, cancellation: Cancellation) -> Result<Self, BudgetError> {
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > Duration::from_secs(30) {
            return Err(BudgetError::InvalidDeadline);
        }
        Ok(Self {
            inner: AttemptBudget {
                deadline,
                cancellation,
            },
        })
    }
    pub fn check(&self) -> Result<(), BudgetError> {
        self.inner.check()
    }
    pub fn deadline(&self) -> Instant {
        self.inner.deadline()
    }
    pub fn remaining(&self) -> Result<Duration, BudgetError> {
        self.inner.remaining()
    }
    /// Same drop and detached-work limitations as `AttemptBudget::supervise`.
    pub async fn supervise<F: Future>(&self, work: F) -> Result<F::Output, BudgetError> {
        self.inner.supervise(work).await
    }
}
impl sealed::Sealed for SessionBudget {}
impl BudgetClock for SessionBudget {
    fn check(&self) -> Result<(), BudgetError> {
        SessionBudget::check(self)
    }
    fn deadline(&self) -> Instant {
        SessionBudget::deadline(self)
    }
    fn remaining(&self) -> Result<Duration, BudgetError> {
        SessionBudget::remaining(self)
    }
    async fn supervise<F: Future>(&self, work: F) -> Result<F::Output, BudgetError> {
        SessionBudget::supervise(self, work).await
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod railway_policy_tests {
    use super::*;
    #[test]
    fn extended_budget_is_explicit_finite_and_keeps_cancellation() -> Result<(), BudgetError> {
        let now = Instant::now();
        let cancel = Cancellation::new();
        assert!(
            AttemptBudget::new(now + Duration::from_secs(5), cancel.clone())?
                .into_session(now + Duration::from_secs(78))
                .is_err()
        );
        let bound = AttemptBudget::new(now + Duration::from_secs(5), cancel.clone())?
            .into_session_with_policy(
                now + Duration::from_secs(78),
                ironleaf_session_policy::SessionPolicy::Railway60,
            )?;
        assert_eq!(bound.deadline(), now + Duration::from_secs(78));
        cancel.cancel();
        assert_eq!(bound.check(), Err(BudgetError::Cancelled));
        assert!(
            AttemptBudget::new(now + Duration::from_secs(5), Cancellation::new())?
                .into_session_with_policy(
                    now + Duration::from_secs(79),
                    ironleaf_session_policy::SessionPolicy::Railway60
                )
                .is_err()
        );
        Ok(())
    }
}
