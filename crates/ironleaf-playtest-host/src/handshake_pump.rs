//! Finite scheduling only. Readiness is not authentication or cipher authority;
//! the production callback polls the retained real admission owner.
use crate::launch::LaunchError;
use std::time::Instant;
pub(crate) const MAXIMUM_POLLS: usize = 4096;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Progress {
    Pending,
    Ready,
    Closed,
}
pub(crate) struct HandshakePump {
    deadline: Instant,
    polls: usize,
}
impl HandshakePump {
    pub(crate) fn new(deadline: Instant) -> Self {
        Self { deadline, polls: 0 }
    }
    pub(crate) fn poll(
        &mut self,
        now: Instant,
        cancelled: bool,
        callback: impl FnOnce() -> Result<Progress, LaunchError>,
    ) -> Result<Progress, LaunchError> {
        if cancelled {
            return Err(LaunchError::Runtime("authentication cancelled"));
        }
        if now >= self.deadline {
            return Err(LaunchError::Runtime("original auth deadline expired"));
        }
        if self.polls >= MAXIMUM_POLLS {
            return Err(LaunchError::Runtime("handshake poll budget exhausted"));
        }
        self.polls += 1;
        match callback()? {
            Progress::Closed => Err(LaunchError::Runtime("handshake connection closed")),
            step => Ok(step),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn partial_challenge_response_must_progress_before_transfer() -> Result<(), LaunchError> {
        let now = Instant::now();
        let mut pump = HandshakePump::new(now + Duration::from_secs(10));
        let mut calls = 0;
        let mut transfer = false;
        for expected in [Progress::Pending, Progress::Pending, Progress::Ready] {
            let step = pump.poll(now, false, || {
                calls += 1;
                Ok(expected)
            })?;
            if step == Progress::Ready {
                transfer = true;
            }
            assert_eq!(transfer, calls == 3);
        }
        assert_eq!(calls, 3);
        Ok(())
    }
    #[test]
    fn expiry_cancellation_and_quota_prevent_io_without_clock_extension() -> Result<(), LaunchError>
    {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(10);
        let mut pump = HandshakePump::new(deadline);
        let mut calls = 0;
        assert!(
            pump.poll(deadline, false, || {
                calls += 1;
                Ok(Progress::Ready)
            })
            .is_err()
        );
        assert!(
            pump.poll(now, true, || {
                calls += 1;
                Ok(Progress::Ready)
            })
            .is_err()
        );
        assert_eq!(calls, 0);
        for _ in 0..MAXIMUM_POLLS {
            pump.poll(now, false, || {
                calls += 1;
                Ok(Progress::Pending)
            })?;
        }
        assert!(
            pump.poll(now, false, || {
                calls += 1;
                Ok(Progress::Ready)
            })
            .is_err()
        );
        assert_eq!(calls, MAXIMUM_POLLS);
        assert_eq!(pump.deadline, deadline);
        Ok(())
    }
    #[test]
    fn closed_and_refused_callbacks_cannot_supply_readiness() {
        let now = Instant::now();
        let mut pump = HandshakePump::new(now + Duration::from_secs(10));
        assert!(pump.poll(now, false, || Ok(Progress::Closed)).is_err());
        let refusal = "actual retained owner refused";
        assert_eq!(
            pump.poll(now, false, || Err(LaunchError::Runtime(refusal))),
            Err(LaunchError::Runtime(refusal))
        );
    }
}
