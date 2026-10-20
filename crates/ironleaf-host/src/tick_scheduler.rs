//! Pure finite scheduler. All timestamps share one caller-owned monotonic origin.
//! Missed ticks are dropped; activity never extends the original deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    ZeroPeriod,
    InvalidCatchUpBound,
    DeadlineNotAfterStart,
    TimestampRegressed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickBatch {
    pub first_tick_at_ns: u64,
    pub period_ns: u64,
    pub ticks: u32,
    pub skipped_ticks: u64,
    pub wake_at_ns: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickDecision {
    Wait { wake_at_ns: u64 },
    Ready(TickBatch),
    Expired,
}
/// Shared accepted-session decision path. This first extraction preserves the
/// deployed driver's order exactly, including consumption before readiness.
/// It lets actual framed regressions expose that ordering before it is repaired.
pub struct SessionTickDriver {
    scheduler: TickScheduler,
}
impl SessionTickDriver {
    pub fn new(start: u64, deadline: u64, period: u64) -> Result<Self, ScheduleError> {
        Ok(Self {
            scheduler: TickScheduler::new(start, deadline, period, 1)?,
        })
    }
    pub fn poll(&mut self, now: u64, ready: bool) -> Result<TickDecision, ScheduleError> {
        match self.scheduler.poll(now)? {
            TickDecision::Ready(batch) if !ready => Ok(TickDecision::Wait {
                wake_at_ns: batch.wake_at_ns,
            }),
            decision => Ok(decision),
        }
    }
}
pub struct TickScheduler {
    period: u64,
    maximum: u32,
    deadline: u64,
    next: u64,
    observed: u64,
}
impl TickScheduler {
    pub fn new(
        start: u64,
        deadline: u64,
        period: u64,
        maximum: u32,
    ) -> Result<Self, ScheduleError> {
        if period == 0 {
            return Err(ScheduleError::ZeroPeriod);
        }
        if maximum == 0 || maximum > 256 {
            return Err(ScheduleError::InvalidCatchUpBound);
        }
        if deadline <= start {
            return Err(ScheduleError::DeadlineNotAfterStart);
        }
        Ok(Self {
            period,
            maximum,
            deadline,
            next: start.saturating_add(period).min(deadline),
            observed: start,
        })
    }
    pub fn deadline_ns(&self) -> u64 {
        self.deadline
    }
    pub fn poll(&mut self, now: u64) -> Result<TickDecision, ScheduleError> {
        if now < self.observed {
            return Err(ScheduleError::TimestampRegressed);
        }
        self.observed = now;
        if now >= self.deadline {
            return Ok(TickDecision::Expired);
        }
        if now < self.next {
            return Ok(TickDecision::Wait {
                wake_at_ns: self.next,
            });
        }
        let due = (now - self.next) / self.period + 1;
        let ticks = due.min(u64::from(self.maximum)) as u32;
        let first = self.next;
        self.next = (u128::from(self.next) + u128::from(due) * u128::from(self.period))
            .min(u128::from(self.deadline)) as u64;
        Ok(TickDecision::Ready(TickBatch {
            first_tick_at_ns: first,
            period_ns: self.period,
            ticks,
            skipped_ticks: due - u64::from(ticks),
            wake_at_ns: self.next,
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_boundary_and_no_duplicate() -> Result<(), ScheduleError> {
        let mut scheduler = TickScheduler::new(0, 100, 10, 1)?;
        assert_eq!(scheduler.poll(9)?, TickDecision::Wait { wake_at_ns: 10 });
        assert!(matches!(
            scheduler.poll(10)?,
            TickDecision::Ready(TickBatch {
                ticks: 1,
                skipped_ticks: 0,
                ..
            })
        ));
        assert_eq!(scheduler.poll(10)?, TickDecision::Wait { wake_at_ns: 20 });
        Ok(())
    }
    #[test]
    fn lag_drops_backlog_and_deadline_wins() -> Result<(), ScheduleError> {
        let mut scheduler = TickScheduler::new(0, 100, 10, 2)?;
        assert!(matches!(
            scheduler.poll(95)?,
            TickDecision::Ready(TickBatch {
                ticks: 2,
                skipped_ticks: 7,
                wake_at_ns: 100,
                ..
            })
        ));
        assert_eq!(scheduler.poll(100)?, TickDecision::Expired);
        assert_eq!(scheduler.poll(99), Err(ScheduleError::TimestampRegressed));
        assert_eq!(scheduler.deadline_ns(), 100);
        Ok(())
    }
    #[test]
    fn overflow_and_invalid_policy_are_finite() -> Result<(), ScheduleError> {
        assert!(matches!(
            TickScheduler::new(0, 1, 0, 1),
            Err(ScheduleError::ZeroPeriod)
        ));
        assert!(matches!(
            TickScheduler::new(0, 1, 1, 257),
            Err(ScheduleError::InvalidCatchUpBound)
        ));
        assert!(matches!(
            TickScheduler::new(1, 1, 1, 1),
            Err(ScheduleError::DeadlineNotAfterStart)
        ));
        let mut scheduler = TickScheduler::new(u64::MAX - 2, u64::MAX, 10, 1)?;
        assert_eq!(
            scheduler.poll(u64::MAX - 1)?,
            TickDecision::Wait {
                wake_at_ns: u64::MAX
            }
        );
        assert_eq!(scheduler.poll(u64::MAX)?, TickDecision::Expired);
        let mut maximum = TickScheduler::new(0, u64::MAX, 1, 256)?;
        assert!(matches!(
            maximum.poll(u64::MAX - 1)?,
            TickDecision::Ready(TickBatch {
                ticks: 256,
                wake_at_ns: u64::MAX,
                ..
            })
        ));
        Ok(())
    }
}
