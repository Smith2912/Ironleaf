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

#[cfg(test)]
mod tests;
