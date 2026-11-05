//! Original monotonic window checks only. These fields grant no admission.
use ironleaf_session_policy::SessionPolicy;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowError {
    Order,
    FutureOrigin,
    Expired,
    PolicyDuration,
    TerminalReserve,
    Nanoseconds,
    ActualMismatch,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SessionWindow {
    started: Instant,
    auth_deadline: Instant,
    whole_deadline: Instant,
    policy: SessionPolicy,
}

fn scheduler_nanoseconds(duration: Duration) -> Result<u64, WindowError> {
    u64::try_from(duration.as_nanos()).map_err(|_| WindowError::Nanoseconds)
}

impl SessionWindow {
    pub(crate) fn checked(
        started: Instant,
        auth_deadline: Instant,
        whole_deadline: Instant,
        policy: SessionPolicy,
        now: Instant,
    ) -> Result<Self, WindowError> {
        if now < started {
            return Err(WindowError::FutureOrigin);
        }
        let auth_duration = auth_deadline
            .checked_duration_since(started)
            .filter(|d| !d.is_zero())
            .ok_or(WindowError::Order)?;
        let duration = whole_deadline
            .checked_duration_since(started)
            .filter(|d| !d.is_zero())
            .ok_or(WindowError::Order)?;
        if duration < auth_duration {
            return Err(WindowError::Order);
        }
        if duration > Duration::from_secs(policy.whole_seconds()) {
            return Err(WindowError::PolicyDuration);
        }
        let play_deadline = whole_deadline
            .checked_sub(Duration::from_secs(policy.terminal_seconds()))
            .filter(|&until| until > auth_deadline)
            .ok_or(WindowError::TerminalReserve)?;
        scheduler_nanoseconds(duration)?;
        scheduler_nanoseconds(
            play_deadline
                .checked_duration_since(started)
                .ok_or(WindowError::Order)?,
        )?;
        let result = Self {
            started,
            auth_deadline,
            whole_deadline,
            policy,
        };
        result.check_live(now)?;
        Ok(result)
    }

    pub(crate) fn check_live(self, now: Instant) -> Result<(), WindowError> {
        if now < self.started {
            return Err(WindowError::FutureOrigin);
        }
        if self.whole_deadline <= now {
            return Err(WindowError::Expired);
        }
        scheduler_nanoseconds(
            now.checked_duration_since(self.started)
                .ok_or(WindowError::Order)?,
        )?;
        Ok(())
    }
    pub(crate) fn check_actual(
        self,
        deadline: Instant,
        policy: SessionPolicy,
        now: Instant,
    ) -> Result<(), WindowError> {
        if deadline != self.whole_deadline || policy != self.policy() {
            return Err(WindowError::ActualMismatch);
        }
        self.check_live(now)
    }
    pub(crate) fn started(self) -> Instant {
        self.started
    }
    pub(crate) fn auth_deadline(self) -> Instant {
        self.auth_deadline
    }
    pub(crate) fn whole_deadline(self) -> Instant {
        self.whole_deadline
    }
    pub(crate) fn policy(self) -> SessionPolicy {
        self.policy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha30_has_full_play_after_fifteen_second_preplay_and_terminal_reserve()
    -> Result<(), WindowError> {
        let start = Instant::now();
        let auth = start + Duration::from_secs(10);
        let whole = start + Duration::from_secs(1830);
        SessionWindow::checked(start, auth, whole, SessionPolicy::Alpha30, start)?;
        assert_eq!(
            whole
                - Duration::from_secs(SessionPolicy::Alpha30.terminal_seconds())
                - (start + Duration::from_secs(15)),
            Duration::from_secs(1800)
        );
        assert!(matches!(
            SessionWindow::checked(
                start,
                auth,
                whole + Duration::from_nanos(1),
                SessionPolicy::Alpha30,
                start
            ),
            Err(WindowError::PolicyDuration)
        ));
        Ok(())
    }
    #[test]
    fn fixed_policy_windows_preserve_original_instants_and_shorter_valid_duration()
    -> Result<(), WindowError> {
        let started = Instant::now();
        for (policy, seconds) in [
            (SessionPolicy::Diagnostic, 30),
            (SessionPolicy::Railway60, 78),
            (SessionPolicy::Railway60, 30),
        ] {
            let auth = started + Duration::from_secs(10);
            let whole = started + Duration::from_secs(seconds);
            let window = SessionWindow::checked(started, auth, whole, policy, started)?;
            assert_eq!(window.started(), started);
            assert_eq!(window.auth_deadline(), auth);
            assert_eq!(window.whole_deadline(), whole);
            assert_eq!(window.policy(), policy);
            window.check_actual(whole, policy, started)?;
            assert_eq!(
                window.check_actual(whole - Duration::from_nanos(1), policy, started),
                Err(WindowError::ActualMismatch)
            );
            let other = if policy == SessionPolicy::Diagnostic {
                SessionPolicy::Railway60
            } else {
                SessionPolicy::Diagnostic
            };
            assert_eq!(
                window.check_actual(whole, other, started),
                Err(WindowError::ActualMismatch)
            );
            window.check_live(whole - Duration::from_nanos(1))?;
            assert_eq!(window.check_live(whole), Err(WindowError::Expired));
        }
        Ok(())
    }

    #[test]
    fn future_origin_zero_auth_and_inverted_order_are_refused() -> Result<(), WindowError> {
        let now = Instant::now();
        let auth = now + Duration::from_secs(10);
        let whole = now + Duration::from_secs(30);
        let tiny_future = now + Duration::from_nanos(1);
        assert!(tiny_future > now);
        assert_eq!(
            tiny_future.checked_duration_since(now),
            Some(Duration::from_nanos(1))
        );
        assert!(matches!(
            SessionWindow::checked(
                now + Duration::from_nanos(1),
                auth,
                whole,
                SessionPolicy::Diagnostic,
                now
            ),
            Err(WindowError::FutureOrigin)
        ));
        let window = SessionWindow::checked(now, auth, whole, SessionPolicy::Diagnostic, now)?;
        let tiny_past = now
            .checked_sub(Duration::from_nanos(1))
            .ok_or(WindowError::Order)?;
        assert!(tiny_past < now);
        assert_eq!(
            now.checked_duration_since(tiny_past),
            Some(Duration::from_nanos(1))
        );
        assert_eq!(window.check_live(tiny_past), Err(WindowError::FutureOrigin));
        assert_eq!(
            window.check_actual(whole, SessionPolicy::Diagnostic, tiny_past),
            Err(WindowError::FutureOrigin)
        );
        let portable_gap = Duration::from_millis(1);
        let portable_future = now + portable_gap;
        assert!(portable_future > now);
        assert_eq!(
            portable_future.checked_duration_since(now),
            Some(portable_gap)
        );
        assert!(matches!(
            SessionWindow::checked(portable_future, auth, whole, SessionPolicy::Diagnostic, now),
            Err(WindowError::FutureOrigin)
        ));
        let portable_past = now.checked_sub(portable_gap).ok_or(WindowError::Order)?;
        assert!(portable_past < now);
        assert_eq!(
            now.checked_duration_since(portable_past),
            Some(portable_gap)
        );
        assert_eq!(
            window.check_live(portable_past),
            Err(WindowError::FutureOrigin)
        );
        assert!(matches!(
            SessionWindow::checked(now, now, whole, SessionPolicy::Diagnostic, now),
            Err(WindowError::Order)
        ));
        assert!(matches!(
            SessionWindow::checked(
                now,
                auth,
                now + Duration::from_secs(9),
                SessionPolicy::Diagnostic,
                now
            ),
            Err(WindowError::Order)
        ));
        assert!(matches!(
            SessionWindow::checked(now, auth, now, SessionPolicy::Diagnostic, now),
            Err(WindowError::Order)
        ));
        Ok(())
    }

    #[test]
    fn expired_policy_extension_and_missing_terminal_reserve_are_refused() {
        let start = Instant::now();
        let auth = start + Duration::from_secs(10);
        let whole = start + Duration::from_secs(30);
        assert!(matches!(
            SessionWindow::checked(start, auth, whole, SessionPolicy::Diagnostic, whole),
            Err(WindowError::Expired)
        ));
        assert!(matches!(
            SessionWindow::checked(
                start,
                auth,
                whole + Duration::from_nanos(1),
                SessionPolicy::Diagnostic,
                start
            ),
            Err(WindowError::PolicyDuration)
        ));
        assert!(matches!(
            SessionWindow::checked(
                start,
                auth,
                start + Duration::from_secs(13),
                SessionPolicy::Diagnostic,
                start
            ),
            Err(WindowError::TerminalReserve)
        ));
        assert!(matches!(
            SessionWindow::checked(
                start,
                auth,
                start + Duration::from_secs(12),
                SessionPolicy::Diagnostic,
                start
            ),
            Err(WindowError::TerminalReserve)
        ));
    }

    #[test]
    fn scheduler_conversion_refuses_overflow_instead_of_rebasing() {
        assert_eq!(
            scheduler_nanoseconds(Duration::from_nanos(u64::MAX)),
            Ok(u64::MAX)
        );
        assert_eq!(
            scheduler_nanoseconds(Duration::from_secs(u64::MAX)),
            Err(WindowError::Nanoseconds)
        );
    }
}
