//! Original finite planning only; no auth, cleanup, native or admission evidence.
//! Test-only draft until an actual cleanup producer and usage wiring exist.
//! Segment lengths must describe actual planned native updates, not packet bytes
//! rounded once across independently staged messages. This ledger is independent
//! planning metadata; it neither reads nor enforces the actual native counters.
use std::time::{Duration, Instant};

const SEGMENT: usize = 4096;
const UPDATES: usize = 64;
const BYTES: usize = 256 * 1024;
const ACTIONS: usize = 16;
const STAGES: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompressionPolicy {
    NoCompression,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Incoming,
    Outgoing,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Auth,
    Bootstrap,
    Play,
    Shutdown,
}
impl Stage {
    fn index(self) -> usize {
        match self {
            Self::Auth => 0,
            Self::Bootstrap => 1,
            Self::Play => 2,
            Self::Shutdown => 3,
        }
    }
}
impl Direction {
    fn index(self) -> usize {
        match self {
            Self::Incoming => 0,
            Self::Outgoing => 1,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PolicyError {
    Deadline,
    InvalidDeadline,
    Segment,
    Reservation,
    Phase,
    Actions,
}
/// Exact staged segment lengths supplied by an original fixed transcript plan.
/// Empty lists reserve no work; zero-length individual updates are refused.
pub(crate) struct StageSegments<'a> {
    pub(crate) incoming: &'a [usize],
    pub(crate) outgoing: &'a [usize],
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Usage {
    updates: usize,
    bytes: usize,
}
fn segments(lengths: &[usize]) -> Result<Usage, PolicyError> {
    if lengths.len() > UPDATES {
        return Err(PolicyError::Reservation);
    }
    let mut result = Usage::default();
    for &length in lengths {
        if length == 0 || length > SEGMENT {
            return Err(PolicyError::Segment);
        }
        result.updates += 1;
        result.bytes = result
            .bytes
            .checked_add(length)
            .ok_or(PolicyError::Reservation)?;
    }
    Ok(result)
}
pub(crate) struct SessionPlan {
    auth_deadline: Instant,
    whole_deadline: Instant,
    reservations: [[Usage; 2]; STAGES],
    compression: CompressionPolicy,
}
impl SessionPlan {
    pub(crate) fn new(
        auth_deadline: Instant,
        whole_deadline: Instant,
        stages: [StageSegments<'_>; STAGES],
        compression: CompressionPolicy,
    ) -> Result<Self, PolicyError> {
        let now = Instant::now();
        if auth_deadline <= now
            || whole_deadline < auth_deadline
            || auth_deadline.duration_since(now) > Duration::from_secs(10)
            || whole_deadline.duration_since(now) > Duration::from_secs(30)
        {
            return Err(PolicyError::InvalidDeadline);
        }
        let mut reservations = [[Usage::default(); 2]; STAGES];
        let mut total = [Usage::default(); 2];
        for (index, stage) in stages.into_iter().enumerate() {
            for (direction, lengths) in [stage.incoming, stage.outgoing].into_iter().enumerate() {
                let usage = segments(lengths)?;
                total[direction].updates = total[direction]
                    .updates
                    .checked_add(usage.updates)
                    .ok_or(PolicyError::Reservation)?;
                total[direction].bytes = total[direction]
                    .bytes
                    .checked_add(usage.bytes)
                    .ok_or(PolicyError::Reservation)?;
                if total[direction].updates > UPDATES || total[direction].bytes > BYTES {
                    return Err(PolicyError::Reservation);
                }
                reservations[index][direction] = usage;
            }
        }
        Ok(Self {
            auth_deadline,
            whole_deadline,
            reservations,
            compression,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Auth,
    Play,
    ShutdownAuth,
    ShutdownPlay,
}
struct Ledger {
    plan: SessionPlan,
    used: [[Usage; 2]; STAGES],
    total: [Usage; 2],
    actions: usize,
    phase: Phase,
}
impl Ledger {
    fn check(&self) -> Result<(), PolicyError> {
        let deadline = if matches!(self.phase, Phase::Auth | Phase::ShutdownAuth) {
            self.plan.auth_deadline
        } else {
            self.plan.whole_deadline
        };
        if Instant::now() >= deadline {
            Err(PolicyError::Deadline)
        } else {
            Ok(())
        }
    }
    fn charge(
        &mut self,
        stage: Stage,
        direction: Direction,
        bytes: usize,
    ) -> Result<(), PolicyError> {
        self.check()?;
        let allowed = match self.phase {
            Phase::Auth => matches!(stage, Stage::Auth | Stage::Shutdown),
            Phase::Play => matches!(stage, Stage::Bootstrap | Stage::Play | Stage::Shutdown),
            Phase::ShutdownAuth | Phase::ShutdownPlay => stage == Stage::Shutdown,
        };
        if !allowed {
            return Err(PolicyError::Phase);
        }
        if bytes == 0 || bytes > SEGMENT {
            return Err(PolicyError::Segment);
        }
        let s = stage.index();
        let d = direction.index();
        let next = Usage {
            updates: self.used[s][d]
                .updates
                .checked_add(1)
                .ok_or(PolicyError::Reservation)?,
            bytes: self.used[s][d]
                .bytes
                .checked_add(bytes)
                .ok_or(PolicyError::Reservation)?,
        };
        let total = Usage {
            updates: self.total[d]
                .updates
                .checked_add(1)
                .ok_or(PolicyError::Reservation)?,
            bytes: self.total[d]
                .bytes
                .checked_add(bytes)
                .ok_or(PolicyError::Reservation)?,
        };
        let reserved = self.plan.reservations[s][d];
        if next.updates > reserved.updates
            || next.bytes > reserved.bytes
            || total.updates > UPDATES
            || total.bytes > BYTES
        {
            return Err(PolicyError::Reservation);
        }
        self.used[s][d] = next;
        self.total[d] = total;
        if stage == Stage::Shutdown {
            self.phase = if matches!(self.phase, Phase::Auth | Phase::ShutdownAuth) {
                Phase::ShutdownAuth
            } else {
                Phase::ShutdownPlay
            };
        }
        Ok(())
    }
}
pub(crate) struct AuthPolicy {
    ledger: Ledger,
}
pub(crate) struct PlayPolicy {
    ledger: Ledger,
}
/// Deliberately uninhabited: no owned auth-helper cleanup producer exists yet.
/// No bool, UUID, hash, copied number or host assertion can construct this type.
pub(crate) enum AuthCleanup {}
impl AuthPolicy {
    /// Must be attached before the FIRST cipher update. This pure constructor
    /// neither observes a cipher nor validates correspondence with native use.
    pub(crate) fn new(plan: SessionPlan) -> Result<Self, PolicyError> {
        let ledger = Ledger {
            plan,
            used: [[Usage::default(); 2]; STAGES],
            total: [Usage::default(); 2],
            actions: 0,
            phase: Phase::Auth,
        };
        ledger.check()?;
        Ok(Self { ledger })
    }
    pub(crate) fn charge(
        &mut self,
        stage: Stage,
        direction: Direction,
        bytes: usize,
    ) -> Result<(), PolicyError> {
        self.ledger.charge(stage, direction, bytes)
    }
    /// No production transition can run until a reviewed concrete cleanup
    /// capability replaces this uninhabited gate and preserves actual custody.
    pub(crate) fn into_play(self, cleanup: AuthCleanup) -> Result<PlayPolicy, PolicyError> {
        match cleanup {}
    }
}
impl PlayPolicy {
    pub(crate) fn charge(
        &mut self,
        stage: Stage,
        direction: Direction,
        bytes: usize,
    ) -> Result<(), PolicyError> {
        self.ledger.charge(stage, direction, bytes)
    }
    pub(crate) fn action(&mut self) -> Result<(), PolicyError> {
        self.ledger.check()?;
        if self.ledger.phase != Phase::Play {
            return Err(PolicyError::Phase);
        }
        if self.ledger.actions >= ACTIONS {
            return Err(PolicyError::Actions);
        }
        self.ledger.actions += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // PRIVATE mock completion only. It contains no profile/UUID/hash/bool and
    // cannot construct AuthCleanup, actual Evidence or AdmissionCandidate.
    struct TestBound;
    fn enter_play(mut auth: AuthPolicy, _: TestBound) -> Result<PlayPolicy, PolicyError> {
        auth.ledger.check()?;
        if auth.ledger.phase != Phase::Auth {
            return Err(PolicyError::Phase);
        }
        auth.ledger.phase = Phase::Play;
        Ok(PlayPolicy {
            ledger: auth.ledger,
        })
    }
    fn plan(lengths: [&[usize]; 4]) -> Result<SessionPlan, PolicyError> {
        let now = Instant::now();
        SessionPlan::new(
            now + Duration::from_secs(5),
            now + Duration::from_secs(20),
            lengths.map(|lengths| StageSegments {
                incoming: lengths,
                outgoing: lengths,
            }),
            CompressionPolicy::NoCompression,
        )
    }
    fn snapshot(ledger: &Ledger) -> ([[Usage; 2]; 4], [Usage; 2], usize, Phase) {
        (ledger.used, ledger.total, ledger.actions, ledger.phase)
    }
    #[test]
    fn exact_native_lifetime_reservations_and_actual_segment_counts_are_bounded()
    -> Result<(), PolicyError> {
        let full = [SEGMENT; 16];
        let one_more = [SEGMENT; 17];
        assert!(matches!(
            plan([&full, &full, &full, &one_more]),
            Err(PolicyError::Reservation)
        ));
        let plan = plan([&full, &full, &full, &full])?;
        assert_eq!(plan.compression, CompressionPolicy::NoCompression);
        let mut auth = AuthPolicy::new(plan)?;
        for direction in [Direction::Incoming, Direction::Outgoing] {
            for _ in 0..16 {
                auth.charge(Stage::Auth, direction, SEGMENT)?;
            }
        }
        let mut play = enter_play(auth, TestBound)?;
        for stage in [Stage::Bootstrap, Stage::Play] {
            for direction in [Direction::Incoming, Direction::Outgoing] {
                for _ in 0..16 {
                    play.charge(stage, direction, SEGMENT)?;
                }
            }
        }
        for direction in [Direction::Incoming, Direction::Outgoing] {
            for _ in 0..16 {
                play.charge(Stage::Shutdown, direction, SEGMENT)?;
            }
        }
        assert_eq!(
            play.ledger.total,
            [Usage {
                updates: 64,
                bytes: BYTES
            }; 2]
        );
        let before = snapshot(&play.ledger);
        assert_eq!(
            play.charge(Stage::Shutdown, Direction::Outgoing, 1),
            Err(PolicyError::Reservation)
        );
        assert_eq!(snapshot(&play.ledger), before);
        let sixty_five = [1; 65];
        assert!(matches!(
            super::SessionPlan::new(
                Instant::now() + Duration::from_secs(5),
                Instant::now() + Duration::from_secs(20),
                [
                    StageSegments {
                        incoming: &sixty_five,
                        outgoing: &[]
                    },
                    StageSegments {
                        incoming: &[],
                        outgoing: &[]
                    },
                    StageSegments {
                        incoming: &[],
                        outgoing: &[]
                    },
                    StageSegments {
                        incoming: &[],
                        outgoing: &[]
                    }
                ],
                CompressionPolicy::NoCompression
            ),
            Err(PolicyError::Reservation)
        ));
        Ok(())
    }
    #[test]
    fn stage_credit_and_shutdown_reserve_cannot_be_borrowed_or_reset() -> Result<(), PolicyError> {
        // Reference the uninhabited signature without constructing cleanup.
        let _production_gate: fn(AuthPolicy, AuthCleanup) -> Result<PlayPolicy, PolicyError> =
            AuthPolicy::into_play;
        let mut auth = AuthPolicy::new(plan([&[2], &[3], &[4], &[5]])?)?;
        let before = snapshot(&auth.ledger);
        assert_eq!(
            auth.charge(Stage::Bootstrap, Direction::Outgoing, 1),
            Err(PolicyError::Phase)
        );
        assert_eq!(snapshot(&auth.ledger), before);
        auth.charge(Stage::Auth, Direction::Outgoing, 2)?;
        let before = snapshot(&auth.ledger);
        assert_eq!(
            auth.charge(Stage::Auth, Direction::Outgoing, 1),
            Err(PolicyError::Reservation)
        );
        assert_eq!(snapshot(&auth.ledger), before);
        let mut play = enter_play(auth, TestBound)?;
        assert_eq!(
            play.ledger.total[1],
            Usage {
                updates: 1,
                bytes: 2
            }
        );
        play.charge(Stage::Bootstrap, Direction::Outgoing, 3)?;
        play.charge(Stage::Play, Direction::Outgoing, 4)?;
        play.charge(Stage::Shutdown, Direction::Outgoing, 5)?;
        let before = snapshot(&play.ledger);
        assert_eq!(
            play.charge(Stage::Play, Direction::Incoming, 1),
            Err(PolicyError::Phase)
        );
        assert_eq!(play.action(), Err(PolicyError::Phase));
        assert_eq!(snapshot(&play.ledger), before);
        let mut auth = AuthPolicy::new(plan([&[], &[], &[], &[5]])?)?;
        auth.charge(Stage::Shutdown, Direction::Outgoing, 5)?;
        assert_eq!(auth.ledger.phase, Phase::ShutdownAuth);
        auth.ledger.plan.auth_deadline = Instant::now();
        let before = snapshot(&auth.ledger);
        assert_eq!(
            auth.charge(Stage::Shutdown, Direction::Incoming, 1),
            Err(PolicyError::Deadline)
        );
        assert_eq!(snapshot(&auth.ledger), before);
        Ok(())
    }
    #[test]
    fn immutable_auth_expiry_and_predeclared_whole_deadline_are_distinct() -> Result<(), PolicyError>
    {
        let plan = plan([&[1], &[1], &[1], &[1]])?;
        let auth_deadline = plan.auth_deadline;
        let whole_deadline = plan.whole_deadline;
        let mut auth = AuthPolicy::new(plan)?;
        auth.ledger.plan.auth_deadline = Instant::now();
        let before = snapshot(&auth.ledger);
        assert_eq!(
            auth.charge(Stage::Auth, Direction::Incoming, 1),
            Err(PolicyError::Deadline)
        );
        assert_eq!(snapshot(&auth.ledger), before);
        assert!(matches!(
            enter_play(auth, TestBound),
            Err(PolicyError::Deadline)
        ));
        let mut plan = self::plan([&[1], &[1], &[1], &[1]])?;
        plan.auth_deadline = auth_deadline;
        plan.whole_deadline = whole_deadline;
        let mut play = enter_play(AuthPolicy::new(plan)?, TestBound)?;
        assert_eq!(play.ledger.plan.auth_deadline, auth_deadline);
        assert_eq!(play.ledger.plan.whole_deadline, whole_deadline);
        play.ledger.plan.auth_deadline = Instant::now();
        play.charge(Stage::Bootstrap, Direction::Incoming, 1)?;
        play.ledger.plan.whole_deadline = Instant::now();
        let before = snapshot(&play.ledger);
        assert_eq!(play.action(), Err(PolicyError::Deadline));
        assert_eq!(snapshot(&play.ledger), before);
        Ok(())
    }
    #[test]
    fn finite_actions_segments_and_bad_plans_fail_without_mutation() -> Result<(), PolicyError> {
        let mut play = enter_play(AuthPolicy::new(plan([&[], &[], &[], &[]])?)?, TestBound)?;
        for _ in 0..ACTIONS {
            play.action()?;
        }
        let before = snapshot(&play.ledger);
        assert_eq!(play.action(), Err(PolicyError::Actions));
        for length in [0, SEGMENT + 1, usize::MAX] {
            assert_eq!(
                play.charge(Stage::Play, Direction::Incoming, length),
                Err(PolicyError::Segment)
            );
            assert_eq!(snapshot(&play.ledger), before);
            assert!(matches!(
                plan([&[], &[], &[length], &[]]),
                Err(PolicyError::Segment)
            ));
        }
        let now = Instant::now();
        for (auth, whole) in [
            (now, now + Duration::from_secs(20)),
            (now + Duration::from_secs(11), now + Duration::from_secs(20)),
            (now + Duration::from_secs(5), now + Duration::from_secs(31)),
            (now + Duration::from_secs(5), now + Duration::from_secs(4)),
        ] {
            assert!(matches!(
                SessionPlan::new(
                    auth,
                    whole,
                    [
                        StageSegments {
                            incoming: &[],
                            outgoing: &[]
                        },
                        StageSegments {
                            incoming: &[],
                            outgoing: &[]
                        },
                        StageSegments {
                            incoming: &[],
                            outgoing: &[]
                        },
                        StageSegments {
                            incoming: &[],
                            outgoing: &[]
                        }
                    ],
                    CompressionPolicy::NoCompression
                ),
                Err(PolicyError::InvalidDeadline)
            ));
        }
        Ok(())
    }
}
