//! Pure finite scheduler. All timestamps share one caller-owned monotonic origin.
//! Missed ticks are dropped; activity never extends the original deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    ZeroPeriod,
    InvalidCatchUpBound,
    DeadlineNotAfterStart,
    TimestampRegressed,
    ModelTick,
    CounterOverflow,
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
/// Genuine elapsed intervals retained until the trusted model actually commits.
/// Initial loading grants no debt. At most four server intervals can be retained;
/// delivery bursts and repeated polling cannot create credits or extend deadline.
pub struct SessionTickDriver {
    scheduler: TickScheduler,
    armed: bool,
    observed: u64,
    model_tick: u64,
    lease: bool,
    due_at: [u64; 4],
    expired: bool,
    counters: SessionTickCounters,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionTickCounters {
    pub elapsed: u64,
    pub committed: u64,
    pub discarded: u64,
    pub deferred: u64,
    pub pending: u8,
}
impl SessionTickDriver {
    const MAXIMUM_PENDING: u8 = 4;
    pub fn new(start: u64, deadline: u64, period: u64) -> Result<Self, ScheduleError> {
        Ok(Self {
            scheduler: TickScheduler::new(
                start,
                deadline,
                period,
                u32::from(Self::MAXIMUM_PENDING),
            )?,
            armed: false,
            observed: start,
            model_tick: 0,
            lease: false,
            due_at: [0; 4],
            expired: false,
            counters: SessionTickCounters::default(),
        })
    }
    pub fn counters(&self) -> SessionTickCounters {
        self.counters
    }
    /// `model_tick` must come from the actual resident owner. Returning Ready is
    /// only a lease; output preparation or an unadvanced owed interval does not
    /// retire it. Repeated Ready refers to that same interval until observation
    /// of exactly one committed core step. Caller performs at most one per poll.
    pub fn poll(
        &mut self,
        now: u64,
        ready: bool,
        model_tick: u64,
    ) -> Result<TickDecision, ScheduleError> {
        if now < self.observed {
            return Err(ScheduleError::TimestampRegressed);
        }
        if self.expired || now >= self.scheduler.deadline {
            self.observed = now;
            self.expired = true;
            return Ok(TickDecision::Expired);
        }
        if !self.armed {
            self.observed = now;
            if ready {
                self.scheduler = TickScheduler::new(
                    now,
                    self.scheduler.deadline,
                    self.scheduler.period,
                    u32::from(Self::MAXIMUM_PENDING),
                )?;
                self.model_tick = model_tick;
                self.armed = true;
            }
            return Ok(TickDecision::Wait {
                wake_at_ns: now
                    .saturating_add(self.scheduler.period)
                    .min(self.scheduler.deadline),
            });
        }
        if model_tick != self.model_tick {
            if !self.lease || self.model_tick.checked_add(1) != Some(model_tick) {
                return Err(ScheduleError::ModelTick);
            }
            let before = usize::from(self.counters.pending);
            self.due_at.copy_within(1..before, 0);
            self.counters.pending = self
                .counters
                .pending
                .checked_sub(1)
                .ok_or(ScheduleError::ModelTick)?;
            self.counters.committed = self
                .counters
                .committed
                .checked_add(1)
                .ok_or(ScheduleError::CounterOverflow)?;
            self.due_at[usize::from(self.counters.pending)] = 0;
            self.model_tick = model_tick;
            self.lease = false;
        }
        self.observed = now;
        let mut discarded = 0;
        if let TickDecision::Ready(batch) = self.scheduler.poll(now)? {
            let due = u64::from(batch.ticks)
                .checked_add(batch.skipped_ticks)
                .ok_or(ScheduleError::CounterOverflow)?;
            self.counters.elapsed = self
                .counters
                .elapsed
                .checked_add(due)
                .ok_or(ScheduleError::CounterOverflow)?;
            let retained = batch
                .ticks
                .min(u32::from(Self::MAXIMUM_PENDING - self.counters.pending))
                as u8;
            for index in 0..retained {
                let actual_due = u128::from(batch.first_tick_at_ns)
                    + u128::from(index) * u128::from(batch.period_ns);
                self.due_at[usize::from(self.counters.pending + index)] =
                    u64::try_from(actual_due).map_err(|_| ScheduleError::CounterOverflow)?;
            }
            self.counters.pending += retained;
            discarded = due - u64::from(retained);
            self.counters.discarded = self
                .counters
                .discarded
                .checked_add(discarded)
                .ok_or(ScheduleError::CounterOverflow)?;
        }
        if self.counters.pending != 0 && ready {
            self.lease = true;
            return Ok(TickDecision::Ready(TickBatch {
                first_tick_at_ns: self.due_at[0],
                period_ns: self.scheduler.period,
                ticks: 1,
                skipped_ticks: discarded,
                wake_at_ns: self.scheduler.next,
            }));
        }
        if self.counters.pending != 0 {
            self.counters.deferred = self
                .counters
                .deferred
                .checked_add(1)
                .ok_or(ScheduleError::CounterOverflow)?;
        }
        Ok(TickDecision::Wait {
            wake_at_ns: self.scheduler.next,
        })
    }
}
pub struct TickScheduler {
    period: u64,
    maximum: u32,
    deadline: u64,
    next: u64,
    observed: u64,
}

#[cfg(test)]
mod session_driver_tests {
    use super::*;

    #[test]
    fn no_loading_or_poll_credit_and_only_observed_commit_retires_due_interval()
    -> Result<(), ScheduleError> {
        let mut driver = SessionTickDriver::new(0, 1_000, 10)?;
        assert!(matches!(
            driver.poll(100, false, 4_763)?,
            TickDecision::Wait { .. }
        ));
        assert_eq!(driver.counters(), SessionTickCounters::default());
        assert!(matches!(
            driver.poll(100, true, 4_763)?,
            TickDecision::Wait { wake_at_ns: 110 }
        ));
        for _ in 0..100 {
            assert!(matches!(
                driver.poll(109, true, 4_763)?,
                TickDecision::Wait { .. }
            ));
        }
        assert_eq!(driver.counters().elapsed, 0);
        for _ in 0..100 {
            assert!(matches!(
                driver.poll(110, true, 4_763)?,
                TickDecision::Ready(_)
            ));
        }
        assert_eq!(driver.counters().pending, 1);
        assert_eq!(driver.counters().elapsed, 1);
        assert_eq!(driver.counters().committed, 0);
        assert!(matches!(
            driver.poll(111, true, 4_764)?,
            TickDecision::Wait { .. }
        ));
        assert_eq!(driver.counters().committed, 1);
        assert_eq!(driver.counters().pending, 0);
        let before = driver.counters();
        assert_eq!(driver.poll(111, true, 4_765), Err(ScheduleError::ModelTick));
        assert_eq!(driver.counters(), before);
        assert_eq!(
            driver.poll(110, true, 4_764),
            Err(ScheduleError::TimestampRegressed)
        );
        assert_eq!(driver.counters(), before);
        Ok(())
    }

    #[test]
    fn catchup_is_bounded_consecutive_and_never_extends_absolute_deadline()
    -> Result<(), ScheduleError> {
        let mut driver = SessionTickDriver::new(0, 1_000, 10)?;
        driver.poll(0, true, 100)?;
        assert!(matches!(
            driver.poll(100, false, 100)?,
            TickDecision::Wait { .. }
        ));
        assert_eq!(driver.counters().elapsed, 10);
        assert_eq!(driver.counters().pending, 4);
        assert_eq!(driver.counters().discarded, 6);
        for _ in 0..100 {
            driver.poll(100, false, 100)?;
        }
        assert_eq!(driver.counters().pending, 4);
        assert_eq!(driver.counters().elapsed, 10);
        driver.poll(101, true, 100)?;
        let before = driver.counters();
        assert_eq!(driver.poll(101, true, 102), Err(ScheduleError::ModelTick));
        assert_eq!(driver.counters(), before);
        for committed in 101..=103 {
            assert!(matches!(
                driver.poll(101, true, committed)?,
                TickDecision::Ready(TickBatch { ticks: 1, .. })
            ));
        }
        assert!(matches!(
            driver.poll(101, true, 104)?,
            TickDecision::Wait { .. }
        ));
        assert_eq!(driver.counters().pending, 0);
        assert_eq!(driver.counters().committed, 4);
        assert_eq!(driver.poll(1_000, true, 104)?, TickDecision::Expired);
        assert_eq!(driver.counters().committed, 4);
        Ok(())
    }

    #[test]
    fn expiry_is_terminal_and_later_regressed_timestamp_never_reopens_credit()
    -> Result<(), ScheduleError> {
        let mut driver = SessionTickDriver::new(0, 100, 10)?;
        driver.poll(0, true, 0)?;
        assert_eq!(driver.poll(100, true, 0)?, TickDecision::Expired);
        assert_eq!(
            driver.poll(10, true, 0),
            Err(ScheduleError::TimestampRegressed)
        );
        assert_eq!(driver.poll(101, true, 0)?, TickDecision::Expired);
        assert_eq!(driver.counters(), SessionTickCounters::default());
        Ok(())
    }

    #[test]
    fn retained_intervals_keep_actual_due_timestamps_across_discarded_gaps()
    -> Result<(), ScheduleError> {
        fn due(decision: TickDecision) -> Option<u64> {
            match decision {
                TickDecision::Ready(batch) => Some(batch.first_tick_at_ns),
                _ => None,
            }
        }
        let mut driver = SessionTickDriver::new(0, 1_000, 10)?;
        driver.poll(0, true, 100)?;
        driver.poll(100, false, 100)?;
        assert_eq!(driver.counters().discarded, 6);
        assert_eq!(due(driver.poll(101, true, 100)?), Some(10));
        assert_eq!(due(driver.poll(101, true, 101)?), Some(20));
        assert_eq!(due(driver.poll(101, true, 102)?), Some(30));
        // Original30/40 remain; newly earned110 follows the discarded50..100.
        driver.poll(110, false, 102)?;
        assert_eq!(due(driver.poll(110, true, 102)?), Some(30));
        assert_eq!(due(driver.poll(110, true, 103)?), Some(40));
        assert_eq!(due(driver.poll(110, true, 104)?), Some(110));
        assert!(matches!(
            driver.poll(110, true, 105)?,
            TickDecision::Wait { wake_at_ns: 120 }
        ));
        assert_eq!(driver.counters().elapsed, 11);
        assert_eq!(driver.counters().committed, 5);
        assert_eq!(driver.counters().pending, 0);
        assert_eq!(driver.counters().discarded, 6);
        Ok(())
    }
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
