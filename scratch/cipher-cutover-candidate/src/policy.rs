//! Original finite reservations enforced against the retained pair before use.
//! No cleanup or admission capability and no transition beyond authentication.
use crate::owned::CutoverError;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionPolicy {
    NoCompression,
}
/// Reservations are counts of actual nonempty native updates, each <=4096.
pub struct StageSegments<'a> {
    pub incoming: &'a [usize],
    pub outgoing: &'a [usize],
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    pub(crate) updates: usize,
    pub(crate) bytes: usize,
}
/// Noncloneable, immutable plan installed before the first cipher update.
/// Order is authentication, bootstrap, play, shutdown. Reserved continuation
/// work cannot be used: a concrete cleanup-bound transition is still absent.
pub struct SessionPlan {
    auth_deadline: Instant,
    whole_deadline: Instant,
    reservations: [[Usage; 2]; 4],
}
impl SessionPlan {
    pub fn new(
        auth_deadline: Instant,
        whole_deadline: Instant,
        stages: [StageSegments<'_>; 4],
        _compression: CompressionPolicy,
    ) -> Result<Self, CutoverError> {
        let now = Instant::now();
        if auth_deadline <= now
            || whole_deadline < auth_deadline
            || auth_deadline.duration_since(now) > Duration::from_secs(10)
            || whole_deadline.duration_since(now) > Duration::from_secs(30)
        {
            return Err(CutoverError::InvalidDeadline);
        }
        let mut reservations = [[Usage::default(); 2]; 4];
        let mut total = [Usage::default(); 2];
        for (stage, segments) in stages.into_iter().enumerate() {
            for (direction, lengths) in [segments.incoming, segments.outgoing]
                .into_iter()
                .enumerate()
            {
                for &length in lengths {
                    if length == 0 || length > 4096 {
                        return Err(CutoverError::Policy);
                    }
                    let next = &mut reservations[stage][direction];
                    next.updates = next.updates.checked_add(1).ok_or(CutoverError::Policy)?;
                    next.bytes = next.bytes.checked_add(length).ok_or(CutoverError::Policy)?;
                    total[direction].updates += 1;
                    total[direction].bytes = total[direction]
                        .bytes
                        .checked_add(length)
                        .ok_or(CutoverError::Policy)?;
                    if total[direction].updates > 64 || total[direction].bytes > 256 * 1024 {
                        return Err(CutoverError::Policy);
                    }
                }
            }
        }
        Ok(Self {
            auth_deadline,
            whole_deadline,
            reservations,
        })
    }
    pub fn auth_deadline(&self) -> Instant {
        self.auth_deadline
    }
    pub fn whole_deadline(&self) -> Instant {
        self.whole_deadline
    }
}
pub(crate) struct Ledger {
    plan: SessionPlan,
    used: [[Usage; 2]; 4],
    total: [Usage; 2],
    shutdown: bool,
}
impl Ledger {
    pub(crate) fn new(plan: SessionPlan) -> Self {
        Self {
            plan,
            used: [[Usage::default(); 2]; 4],
            total: [Usage::default(); 2],
            shutdown: false,
        }
    }
    pub(crate) fn verify(&self, actual: [Usage; 2]) -> Result<(), CutoverError> {
        if self.total != actual {
            Err(CutoverError::Policy)
        } else {
            Ok(())
        }
    }
    /// Charge before native call; even failed admitted calls never refund.
    pub(crate) fn charge(
        &mut self,
        direction: usize,
        bytes: usize,
        shutdown: bool,
        actual: [Usage; 2],
    ) -> Result<(), CutoverError> {
        self.verify(actual)?;
        if Instant::now() >= self.plan.auth_deadline {
            return Err(CutoverError::Expired);
        }
        if self.shutdown && !shutdown || bytes == 0 || bytes > 4096 {
            return Err(CutoverError::Policy);
        }
        let stage = if shutdown { 3 } else { 0 };
        let next = Usage {
            updates: self.used[stage][direction].updates + 1,
            bytes: self.used[stage][direction].bytes + bytes,
        };
        let reserved = self.plan.reservations[stage][direction];
        if next.updates > reserved.updates || next.bytes > reserved.bytes {
            return Err(CutoverError::Policy);
        }
        self.used[stage][direction] = next;
        self.total[direction].updates += 1;
        self.total[direction].bytes += bytes;
        self.shutdown |= shutdown;
        Ok(())
    }
}
