//! Original finite reservations enforced against the retained pair before use.
//! Actual continuation requires consuming sealed completed service work.
//! The ledger owns no identity/admission authority; pure tests use mock tokens.
use crate::owned::CutoverError;
use ironleaf_session_policy::SessionPolicy;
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
/// Order is authentication, bootstrap, play, shutdown. Actual continuation
/// requires consuming sealed service completion through bounded-session.
pub struct SessionPlan {
    auth_deadline: Instant,
    whole_deadline: Instant,
    reservations: [[Usage; 2]; 4],
    profile: SessionPolicy,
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
                    total[direction].updates = total[direction]
                        .updates
                        .checked_add(1)
                        .ok_or(CutoverError::Policy)?;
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
            profile: SessionPolicy::Diagnostic,
        })
    }
    pub fn railway60(
        auth_deadline: Instant,
        whole_deadline: Instant,
    ) -> Result<Self, CutoverError> {
        let now = Instant::now();
        if auth_deadline <= now
            || whole_deadline < auth_deadline
            || auth_deadline.duration_since(now) > Duration::from_secs(10)
            || whole_deadline.duration_since(now) > Duration::from_secs(78)
        {
            return Err(CutoverError::InvalidDeadline);
        }
        let u = |updates, bytes| Usage { updates, bytes };
        Ok(Self {
            auth_deadline,
            whole_deadline,
            profile: SessionPolicy::Railway60,
            reservations: [
                [u(2, 8192), u(0, 0)],
                [u(1536, 256 * 1024), u(64, 256 * 1024)],
                [u(6400, 4 * 1024 * 1024), u(6400, 4 * 1024 * 1024)],
                [u(0, 0), u(1, 512)],
            ],
        })
    }
    fn region_loading_usage(
        outgoing_bytes: usize,
        outgoing_updates: usize,
    ) -> Result<Usage, CutoverError> {
        if outgoing_bytes == 0
            || outgoing_bytes > 768 * 1024
            || outgoing_updates == 0
            || outgoing_updates > 256
        {
            return Err(CutoverError::Policy);
        }
        Ok(Usage {
            updates: outgoing_updates,
            bytes: outgoing_bytes,
        })
    }

    /// One explicitly staged disposable region. Login, incoming bootstrap,
    /// Play and shutdown retain Railway60 reservations and deadlines.
    pub fn railway60_region_loading(
        auth_deadline: Instant,
        whole_deadline: Instant,
        outgoing_bytes: usize,
        outgoing_updates: usize,
    ) -> Result<Self, CutoverError> {
        let outgoing = Self::region_loading_usage(outgoing_bytes, outgoing_updates)?;
        let mut plan = Self::railway60(auth_deadline, whole_deadline)?;
        plan.reservations[1][1] = outgoing;
        Ok(plan)
    }

    /// Explicit finite alpha reservation; auth/bootstrap/shutdown retain Railway60 limits.
    pub fn alpha30(auth_deadline: Instant, whole_deadline: Instant) -> Result<Self, CutoverError> {
        let now = Instant::now();
        if auth_deadline <= now
            || whole_deadline < auth_deadline
            || auth_deadline.duration_since(now) > Duration::from_secs(10)
            || whole_deadline.duration_since(now) > Duration::from_secs(1830)
        {
            return Err(CutoverError::InvalidDeadline);
        }
        let scaled = |n: usize| n.checked_mul(30).ok_or(CutoverError::Policy);
        let u = |updates, bytes| Usage { updates, bytes };
        let play = u(scaled(6400)?, scaled(4 * 1024 * 1024)?);
        Ok(Self {
            auth_deadline,
            whole_deadline,
            profile: SessionPolicy::Alpha30,
            reservations: [
                [u(2, 8192), u(0, 0)],
                [u(1536, 256 * 1024), u(64, 256 * 1024)],
                [play, play],
                [u(0, 0), u(1, 512)],
            ],
        })
    }

    /// One explicitly staged disposable region under Alpha30. Login, incoming
    /// bootstrap, Play and shutdown retain Alpha30 reservations and deadlines.
    pub fn alpha30_region_loading(
        auth_deadline: Instant,
        whole_deadline: Instant,
        outgoing_bytes: usize,
        outgoing_updates: usize,
    ) -> Result<Self, CutoverError> {
        let outgoing = Self::region_loading_usage(outgoing_bytes, outgoing_updates)?;
        let mut plan = Self::alpha30(auth_deadline, whole_deadline)?;
        plan.reservations[1][1] = outgoing;
        Ok(plan)
    }

    /// Explicit 24h multiplayer session reservation; auth/bootstrap/shutdown retain Railway60 bounds.
    pub fn multiplayer(
        auth_deadline: Instant,
        whole_deadline: Instant,
    ) -> Result<Self, CutoverError> {
        let now = Instant::now();
        if auth_deadline <= now
            || whole_deadline < auth_deadline
            || auth_deadline.duration_since(now) > Duration::from_secs(10)
            || whole_deadline.duration_since(now) > Duration::from_secs(86_400)
        {
            return Err(CutoverError::InvalidDeadline);
        }
        let u = |updates, bytes| Usage { updates, bytes };
        let play = u(8_000_000, 2_000_000_000);
        Ok(Self {
            auth_deadline,
            whole_deadline,
            profile: SessionPolicy::Multiplayer,
            reservations: [
                [u(2, 8192), u(0, 0)],
                [u(1536, 256 * 1024), u(64, 256 * 1024)],
                [play, play],
                [u(0, 0), u(1, 512)],
            ],
        })
    }

    /// One explicitly staged disposable region under Multiplayer.
    pub fn multiplayer_region_loading(
        auth_deadline: Instant,
        whole_deadline: Instant,
        outgoing_bytes: usize,
        outgoing_updates: usize,
    ) -> Result<Self, CutoverError> {
        let outgoing = Self::region_loading_usage(outgoing_bytes, outgoing_updates)?;
        let mut plan = Self::multiplayer(auth_deadline, whole_deadline)?;
        plan.reservations[1][1] = outgoing;
        Ok(plan)
    }
    pub fn profile(&self) -> SessionPolicy {
        self.profile
    }
    pub fn auth_deadline(&self) -> Instant {
        self.auth_deadline
    }
    pub fn whole_deadline(&self) -> Instant {
        self.whole_deadline
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Auth,
    #[cfg_attr(
        all(not(test), not(feature = "bounded-session")),
        expect(
            dead_code,
            reason = "Continuation requires the bounded-session feature"
        )
    )]
    Bootstrap,
    #[cfg_attr(
        all(not(test), not(feature = "bounded-session")),
        expect(
            dead_code,
            reason = "Continuation requires the bounded-session feature"
        )
    )]
    Play,
    ShutdownAuth,
    ShutdownContinuation,
}
pub(crate) struct Ledger {
    plan: SessionPlan,
    used: [[Usage; 2]; 4],
    total: [Usage; 2],
    phase: Phase,
    actions: usize,
}
impl Ledger {
    pub(crate) fn new(plan: SessionPlan) -> Self {
        Self {
            plan,
            used: [[Usage::default(); 2]; 4],
            total: [Usage::default(); 2],
            phase: Phase::Auth,
            actions: 0,
        }
    }
    pub(crate) fn profile(&self) -> SessionPolicy {
        self.plan.profile
    }
    pub(crate) fn verify(&self, actual: [Usage; 2]) -> Result<(), CutoverError> {
        if self.total != actual {
            Err(CutoverError::Policy)
        } else {
            Ok(())
        }
    }
    fn check(&self) -> Result<(), CutoverError> {
        let deadline = match self.phase {
            Phase::Auth | Phase::ShutdownAuth => self.plan.auth_deadline,
            Phase::Bootstrap | Phase::Play | Phase::ShutdownContinuation => {
                self.plan.whole_deadline
            }
        };
        if Instant::now() >= deadline {
            Err(CutoverError::Expired)
        } else {
            Ok(())
        }
    }
    /// Only a sealed-completion owner can enter Play in production.
    #[cfg_attr(
        all(not(test), not(feature = "bounded-session")),
        expect(
            dead_code,
            reason = "Continuation requires the bounded-session feature"
        )
    )]
    pub(crate) fn action(&mut self) -> Result<(), CutoverError> {
        self.check()?;
        if self.phase != Phase::Play || self.actions >= self.profile().envelopes() {
            return Err(CutoverError::Policy);
        }
        if matches!(
            self.profile(),
            SessionPolicy::Railway60 | SessionPolicy::Alpha30 | SessionPolicy::Multiplayer
        ) {
            let remaining = self.plan.reservations[2][1];
            let used = self.used[2][1];
            // Conservative headroom for four outbox packets, deferred ACK,
            // health and control. No phase borrowing, credit reset or refund.
            if remaining.updates - used.updates < 8 || remaining.bytes - used.bytes < 4096 {
                return Err(CutoverError::Policy);
            }
        }
        self.actions += 1;
        Ok(())
    }
    #[cfg(any(test, feature = "bounded-session"))]
    pub(crate) fn enter_completed_bootstrap(
        &mut self,
        actual: [Usage; 2],
    ) -> Result<(), CutoverError> {
        self.verify(actual)?;
        self.check()?;
        if self.phase != Phase::Auth {
            return Err(CutoverError::Policy);
        }
        self.phase = Phase::Bootstrap;
        self.check()
    }
    #[cfg(any(test, feature = "bounded-session"))]
    pub(crate) fn enter_play(&mut self, actual: [Usage; 2]) -> Result<(), CutoverError> {
        self.verify(actual)?;
        self.check()?;
        if self.phase != Phase::Bootstrap {
            return Err(CutoverError::Policy);
        }
        self.phase = Phase::Play;
        Ok(())
    }
    #[cfg(feature = "bounded-session")]
    pub(crate) fn whole_deadline(&self) -> Instant {
        self.plan.whole_deadline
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
        self.check()?;
        if matches!(
            self.phase,
            Phase::ShutdownAuth | Phase::ShutdownContinuation
        ) && !shutdown
            || bytes == 0
            || bytes > 4096
        {
            return Err(CutoverError::Policy);
        }
        let stage = if shutdown {
            3
        } else {
            match self.phase {
                Phase::Auth => 0,
                Phase::Bootstrap => 1,
                Phase::Play => 2,
                Phase::ShutdownAuth | Phase::ShutdownContinuation => {
                    return Err(CutoverError::Policy);
                }
            }
        };
        let next = Usage {
            updates: self.used[stage][direction]
                .updates
                .checked_add(1)
                .ok_or(CutoverError::Policy)?,
            bytes: self.used[stage][direction]
                .bytes
                .checked_add(bytes)
                .ok_or(CutoverError::Policy)?,
        };
        let reserved = self.plan.reservations[stage][direction];
        if next.updates > reserved.updates || next.bytes > reserved.bytes {
            return Err(CutoverError::Policy);
        }
        let total = Usage {
            updates: self.total[direction]
                .updates
                .checked_add(1)
                .ok_or(CutoverError::Policy)?,
            bytes: self.total[direction]
                .bytes
                .checked_add(bytes)
                .ok_or(CutoverError::Policy)?,
        };
        self.used[stage][direction] = next;
        self.total[direction] = total;
        if shutdown {
            self.phase = if matches!(self.phase, Phase::Auth | Phase::ShutdownAuth) {
                Phase::ShutdownAuth
            } else {
                Phase::ShutdownContinuation
            };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Private original mock token: cannot be created in native/public code and
    // contains no identity, cleanup receipt, socket or service authority.
    struct MockCleanup;
    fn enter_bootstrap(ledger: &mut Ledger, _: MockCleanup) -> Result<(), CutoverError> {
        ledger.enter_completed_bootstrap(ledger.total)
    }
    fn enter_play(ledger: &mut Ledger) -> Result<(), CutoverError> {
        ledger.enter_play(ledger.total)
    }
    fn ledger() -> Result<Ledger, CutoverError> {
        let now = Instant::now();
        Ok(Ledger::new(SessionPlan::new(
            now + Duration::from_secs(5),
            now + Duration::from_secs(20),
            std::array::from_fn(|_| StageSegments {
                incoming: &[4096; 16],
                outgoing: &[4096; 16],
            }),
            CompressionPolicy::NoCompression,
        )?))
    }
    fn snapshot(ledger: &Ledger) -> ([[Usage; 2]; 4], [Usage; 2], Phase, usize) {
        (ledger.used, ledger.total, ledger.phase, ledger.actions)
    }
    #[test]
    fn alpha30_keeps_stage_reservations_and_play_output_headroom() -> Result<(), CutoverError> {
        let now = Instant::now();
        let plan = SessionPlan::alpha30(
            now + Duration::from_secs(5),
            now + Duration::from_secs(1830),
        )?;
        assert_eq!(plan.profile(), SessionPolicy::Alpha30);
        assert_eq!(
            plan.reservations[0][0],
            Usage {
                updates: 2,
                bytes: 8192
            }
        );
        assert_eq!(
            plan.reservations[1][0],
            Usage {
                updates: 1536,
                bytes: 256 * 1024
            }
        );
        assert_eq!(
            plan.reservations[2][1],
            Usage {
                updates: 6400 * 30,
                bytes: 4 * 1024 * 1024 * 30
            }
        );
        assert_eq!(
            plan.reservations[3][1],
            Usage {
                updates: 1,
                bytes: 512
            }
        );
        let mut ledger = Ledger::new(plan);
        enter_bootstrap(&mut ledger, MockCleanup)?;
        enter_play(&mut ledger)?;
        ledger.used[2][1].updates = 6400 * 30 - 7;
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        assert_eq!(ledger.actions, 0);
        ledger.used[2][1].updates -= 1;
        ledger.action()?;
        Ok(())
    }
    #[test]
    fn charge_arithmetic_overflow_refuses_without_mutating() -> Result<(), CutoverError> {
        let mut ledger = ledger()?;
        ledger.total[0].updates = usize::MAX;
        let before = snapshot(&ledger);
        assert_eq!(
            ledger.charge(0, 1, false, ledger.total),
            Err(CutoverError::Policy)
        );
        assert_eq!(snapshot(&ledger), before);
        Ok(())
    }
    #[test]
    fn railway_stage_caps_output_headroom_and_action_limit_preserve_custody()
    -> Result<(), CutoverError> {
        let now = Instant::now();
        let plan =
            SessionPlan::railway60(now + Duration::from_secs(5), now + Duration::from_secs(78))?;
        assert_eq!(
            plan.reservations
                .iter()
                .map(|s| s[0].updates)
                .sum::<usize>(),
            7938
        );
        assert_eq!(
            plan.reservations
                .iter()
                .map(|s| s[1].updates)
                .sum::<usize>(),
            6465
        );
        let mut ledger = Ledger::new(plan);
        enter_bootstrap(&mut ledger, MockCleanup)?;
        let mut actual = ledger.total;
        for _ in 0..1536 {
            ledger.charge(0, 1, false, actual)?;
            actual[0].updates += 1;
            actual[0].bytes += 1;
        }
        let before = snapshot(&ledger);
        assert_eq!(
            ledger.charge(0, 1, false, actual),
            Err(CutoverError::Policy)
        );
        assert_eq!(snapshot(&ledger), before);
        enter_play(&mut ledger)?;
        for _ in 0..8192 {
            ledger.action()?;
        }
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        let mut ledger = Ledger::new(SessionPlan::railway60(
            now + Duration::from_secs(5),
            now + Duration::from_secs(78),
        )?);
        enter_bootstrap(&mut ledger, MockCleanup)?;
        enter_play(&mut ledger)?;
        // One less than worst-response headroom is rejected BEFORE a caller can mutate.
        ledger.used[2][1].updates = 6393;
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        assert_eq!(ledger.actions, 0);
        ledger.used[2][1].updates = 6392;
        ledger.used[2][1].bytes = 4 * 1024 * 1024 - 4095;
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        assert_eq!(ledger.actions, 0);
        ledger.used[2][1].bytes -= 1;
        ledger.action()?;
        Ok(())
    }
    #[test]
    fn loading_small_reads_exhaust_bootstrap_updates_before_bytes_or_actions()
    -> Result<(), CutoverError> {
        let now = Instant::now();
        let mut ledger = Ledger::new(SessionPlan::new(
            now + Duration::from_secs(5),
            now + Duration::from_secs(20),
            [
                StageSegments {
                    incoming: &[4096; 2],
                    outgoing: &[],
                },
                StageSegments {
                    incoming: &[4096; 32],
                    outgoing: &[],
                },
                StageSegments {
                    incoming: &[4096; 16],
                    outgoing: &[],
                },
                StageSegments {
                    incoming: &[],
                    outgoing: &[512],
                },
            ],
            CompressionPolicy::NoCompression,
        )?);
        let mut actual = [Usage::default(); 2];
        ledger.charge(0, 2, false, actual)?;
        actual[0] = Usage {
            updates: 1,
            bytes: 2,
        };
        enter_bootstrap(&mut ledger, MockCleanup)?;
        // Model separate tiny encrypted reads, not a claim about live TCP grouping.
        for _ in 0..32 {
            ledger.charge(0, 2, false, actual)?;
            actual[0].updates += 1;
            actual[0].bytes += 2;
        }
        let before = snapshot(&ledger);
        assert_eq!(ledger.actions, 0);
        assert_eq!(
            actual[0],
            Usage {
                updates: 33,
                bytes: 66
            }
        );
        assert_eq!(
            ledger.charge(0, 2, false, actual),
            Err(CutoverError::Policy)
        );
        assert_eq!(snapshot(&ledger), before);
        // Reserved Play credit is unavailable while loading remains Bootstrap.
        assert_eq!(ledger.phase, Phase::Bootstrap);
        assert_eq!(ledger.used[2][0], Usage::default());
        Ok(())
    }

    #[test]
    fn mock_continuation_spends_each_reserved_stage_without_reset() -> Result<(), CutoverError> {
        let mut ledger = ledger()?;
        let mut actual = [Usage::default(); 2];
        for phase in [
            Phase::Auth,
            Phase::Bootstrap,
            Phase::Play,
            Phase::ShutdownContinuation,
        ] {
            match phase {
                Phase::Bootstrap => enter_bootstrap(&mut ledger, MockCleanup)?,
                Phase::Play => enter_play(&mut ledger)?,
                _ => (),
            }
            for direction in 0..2 {
                for _ in 0..16 {
                    ledger.charge(
                        direction,
                        4096,
                        phase == Phase::ShutdownContinuation,
                        actual,
                    )?;
                    actual[direction].updates += 1;
                    actual[direction].bytes += 4096;
                    ledger.verify(actual)?;
                }
            }
            assert_eq!(ledger.phase, phase);
            let before = snapshot(&ledger);
            assert_eq!(
                ledger.charge(0, 1, phase == Phase::ShutdownContinuation, actual),
                Err(CutoverError::Policy)
            );
            assert_eq!(snapshot(&ledger), before);
        }
        assert_eq!(
            actual,
            [Usage {
                updates: 64,
                bytes: 256 * 1024
            }; 2]
        );
        let before = snapshot(&ledger);
        assert_eq!(ledger.charge(0, 1, true, actual), Err(CutoverError::Policy));
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        assert_eq!(snapshot(&ledger), before);
        Ok(())
    }
    #[test]
    fn mock_play_actions_are_sixteen_and_shutdown_is_absorbing() -> Result<(), CutoverError> {
        let mut ledger = ledger()?;
        let before = snapshot(&ledger);
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        assert_eq!(snapshot(&ledger), before);
        enter_bootstrap(&mut ledger, MockCleanup)?;
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        enter_play(&mut ledger)?;
        for _ in 0..16 {
            ledger.action()?;
        }
        let before = snapshot(&ledger);
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        assert_eq!(snapshot(&ledger), before);
        ledger.charge(1, 1, true, [Usage::default(); 2])?;
        let before = snapshot(&ledger);
        assert_eq!(ledger.action(), Err(CutoverError::Policy));
        assert_eq!(
            ledger.charge(0, 1, false, ledger.total),
            Err(CutoverError::Policy)
        );
        assert_eq!(
            enter_bootstrap(&mut ledger, MockCleanup),
            Err(CutoverError::Policy)
        );
        assert_eq!(enter_play(&mut ledger), Err(CutoverError::Policy));
        assert_eq!(snapshot(&ledger), before);
        Ok(())
    }
    #[test]
    fn mock_continuation_keeps_auth_and_whole_expiry_distinct() -> Result<(), CutoverError> {
        let mut expired_auth = ledger()?;
        expired_auth.plan.auth_deadline = Instant::now();
        let before = snapshot(&expired_auth);
        assert_eq!(
            enter_bootstrap(&mut expired_auth, MockCleanup),
            Err(CutoverError::Expired)
        );
        assert_eq!(
            expired_auth.charge(1, 1, true, expired_auth.total),
            Err(CutoverError::Expired)
        );
        assert_eq!(snapshot(&expired_auth), before);
        for phase in [Phase::Bootstrap, Phase::Play, Phase::ShutdownContinuation] {
            let mut ledger = ledger()?;
            let auth = ledger.plan.auth_deadline;
            let whole = ledger.plan.whole_deadline;
            enter_bootstrap(&mut ledger, MockCleanup)?;
            if phase != Phase::Bootstrap {
                enter_play(&mut ledger)?;
            }
            if phase == Phase::ShutdownContinuation {
                ledger.charge(0, 1, true, ledger.total)?;
            }
            assert_eq!(
                (ledger.plan.auth_deadline, ledger.plan.whole_deadline),
                (auth, whole)
            );
            // Test-only expiry injection changes no production/public deadline.
            ledger.plan.auth_deadline = Instant::now();
            ledger.check()?;
            ledger.plan.whole_deadline = Instant::now();
            let before = snapshot(&ledger);
            assert_eq!(
                ledger.charge(1, 1, phase == Phase::ShutdownContinuation, ledger.total),
                Err(CutoverError::Expired)
            );
            assert_eq!(ledger.action(), Err(CutoverError::Expired));
            assert_eq!(snapshot(&ledger), before);
        }
        Ok(())
    }

    #[test]
    fn alpha30_region_loading_retains_alpha30_limits_and_bounds_bootstrap()
    -> Result<(), CutoverError> {
        let now = Instant::now();
        let auth = now + Duration::from_secs(10);
        let whole = now + Duration::from_secs(1830);
        let plan = SessionPlan::alpha30_region_loading(auth, whole, 512 * 1024, 192)?;
        assert_eq!(plan.profile(), SessionPolicy::Alpha30);
        assert_eq!(plan.auth_deadline(), auth);
        assert_eq!(plan.whole_deadline(), whole);
        assert_eq!(
            plan.reservations[1][1],
            Usage {
                updates: 192,
                bytes: 512 * 1024
            }
        );
        assert_eq!(
            plan.reservations[2][1],
            Usage {
                updates: 6400 * 30,
                bytes: 4 * 1024 * 1024 * 30
            }
        );
        assert!(SessionPlan::alpha30_region_loading(auth, whole, 0, 1).is_err());
        assert!(SessionPlan::alpha30_region_loading(auth, whole, 768 * 1024 + 1, 1).is_err());
        assert!(SessionPlan::alpha30_region_loading(auth, whole, 1024, 0).is_err());
        assert!(SessionPlan::alpha30_region_loading(auth, whole, 1024, 257).is_err());
        assert!(
            SessionPlan::alpha30_region_loading(auth, now + Duration::from_secs(1831), 1024, 1)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn multiplayer_and_railway60_region_loading_bounds() -> Result<(), CutoverError> {
        let now = Instant::now();
        let auth = now + Duration::from_secs(10);
        let r60_whole = now + Duration::from_secs(78);
        let r60 = SessionPlan::railway60_region_loading(auth, r60_whole, 256 * 1024, 128)?;
        assert_eq!(r60.profile(), SessionPolicy::Railway60);

        let mp_whole = now + Duration::from_secs(86_400);
        let mp = SessionPlan::multiplayer(auth, mp_whole)?;
        assert_eq!(mp.profile(), SessionPolicy::Multiplayer);
        let mp_reg = SessionPlan::multiplayer_region_loading(auth, mp_whole, 512 * 1024, 192)?;
        assert_eq!(mp_reg.profile(), SessionPolicy::Multiplayer);
        assert_eq!(
            mp_reg.reservations[2][1],
            Usage {
                updates: 8_000_000,
                bytes: 2_000_000_000,
            }
        );
        assert!(SessionPlan::multiplayer(auth, now + Duration::from_secs(86_401)).is_err());

        let mut ledger = Ledger::new(mp);
        let zero = [Usage::default(); 2];
        ledger.enter_completed_bootstrap(zero)?;
        ledger.enter_play(zero)?;
        ledger.action()?;
        Ok(())
    }
}
