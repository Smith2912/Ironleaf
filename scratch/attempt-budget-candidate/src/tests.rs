//! Original deterministic fixtures; no networking, spawned tasks or native calls.
use super::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::task::{Context, Wake, Waker};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type WorkProbe = (Work, Rc<Cell<usize>>, Rc<Cell<usize>>);
struct WakeCount(AtomicUsize);
impl Wake for WakeCount {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
struct Work {
    polls: Rc<Cell<usize>>,
    drops: Rc<Cell<usize>>,
    ready: bool,
    cancel: Option<Cancellation>,
}
impl Future for Work {
    type Output = u8;
    fn poll(self: std::pin::Pin<&mut Self>, _: &mut Context<'_>) -> Poll<u8> {
        self.polls.set(self.polls.get() + 1);
        if let Some(cancel) = &self.cancel {
            cancel.cancel();
        }
        if self.ready {
            Poll::Ready(7)
        } else {
            Poll::Pending
        }
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}
fn work(ready: bool, cancel: Option<Cancellation>) -> WorkProbe {
    let polls = Rc::new(Cell::new(0));
    let drops = Rc::new(Cell::new(0));
    (
        Work {
            polls: polls.clone(),
            drops: drops.clone(),
            ready,
            cancel,
        },
        polls,
        drops,
    )
}
fn runtime() -> Result<tokio::runtime::Runtime, std::io::Error> {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
}
fn budget(cancel: Cancellation) -> Result<AttemptBudget, BudgetError> {
    AttemptBudget::new(Instant::now() + Duration::from_secs(5), cancel)
}
fn context(counter: &Arc<WakeCount>) -> Waker {
    Waker::from(counter.clone())
}

#[test]
fn constructor_and_remaining_preserve_one_absolute_deadline() -> TestResult {
    let c = Cancellation::new();
    for deadline in [Instant::now(), Instant::now() + Duration::from_secs(11)] {
        assert!(matches!(
            AttemptBudget::new(deadline, c.clone()),
            Err(BudgetError::InvalidDeadline)
        ));
    }
    let b = budget(c.clone())?;
    let copy = b.clone();
    assert_eq!(b.deadline(), copy.deadline());
    assert!(b.remaining()? <= Duration::from_secs(5));
    c.cancel();
    c.cancel();
    assert!(c.is_cancelled());
    assert_eq!(b.check(), Err(BudgetError::Cancelled));
    assert_eq!(copy.remaining(), Err(BudgetError::Cancelled));
    Ok(())
}

#[test]
fn pre_refusal_drops_work_without_poll_or_runtime() -> TestResult {
    let c = Cancellation::new();
    let mut b = budget(c.clone())?;
    c.cancel();
    let wake = Arc::new(WakeCount(AtomicUsize::new(0)));
    let waker = context(&wake);
    let mut cx = Context::from_waker(&waker);
    for error in [BudgetError::Cancelled, BudgetError::Deadline] {
        if error == BudgetError::Deadline {
            b.cancellation = Cancellation::new();
            b.deadline = Instant::now();
        }
        let (work, polls, drops) = work(true, None);
        {
            let mut future = pin!(b.supervise(work));
            assert_eq!(future.as_mut().poll(&mut cx), Poll::Ready(Err(error)));
        }
        assert_eq!(polls.get(), 0);
        assert_eq!(drops.get(), 1);
    }
    Ok(())
}

#[test]
fn registered_pending_work_is_woken_and_dropped_on_cancellation() -> TestResult {
    runtime()?.block_on(async {
        let c = Cancellation::new();
        let b = budget(c.clone())?;
        let wake = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker = context(&wake);
        let mut cx = Context::from_waker(&waker);
        let (work, polls, drops) = work(false, None);
        {
            let mut future = pin!(b.supervise(work));
            assert_eq!(future.as_mut().poll(&mut cx), Poll::Pending);
            assert_eq!(polls.get(), 1);
            let before = wake.0.load(Ordering::SeqCst);
            c.cancel();
            assert!(wake.0.load(Ordering::SeqCst) > before);
            assert_eq!(
                future.as_mut().poll(&mut cx),
                Poll::Ready(Err(BudgetError::Cancelled))
            );
        }
        assert_eq!(polls.get(), 1);
        assert_eq!(drops.get(), 1);
        Ok(())
    })
}

#[test]
fn cancellation_during_work_poll_and_ready_result_has_priority() -> TestResult {
    runtime()?.block_on(async {
        for ready in [false, true] {
            let c = Cancellation::new();
            let b = budget(c.clone())?;
            let wake = Arc::new(WakeCount(AtomicUsize::new(0)));
            let waker = context(&wake);
            let mut cx = Context::from_waker(&waker);
            let (work, polls, drops) = work(ready, Some(c));
            {
                let mut future = pin!(b.supervise(work));
                let first = future.as_mut().poll(&mut cx);
                if ready {
                    assert_eq!(first, Poll::Ready(Err(BudgetError::Cancelled)));
                } else {
                    assert_eq!(first, Poll::Pending);
                    assert!(wake.0.load(Ordering::SeqCst) > 0);
                    assert_eq!(
                        future.as_mut().poll(&mut cx),
                        Poll::Ready(Err(BudgetError::Cancelled))
                    );
                }
            }
            assert_eq!(polls.get(), 1);
            assert_eq!(drops.get(), 1);
        }
        Ok(())
    })
}

#[test]
fn multiple_waiters_wake_all_and_new_subscribers_stay_cancelled() -> TestResult {
    runtime()?.block_on(async {
        let c = Cancellation::new();
        let b = budget(c.clone())?;
        let b2 = b.clone();
        let (work1, polls1, drops1) = work(false, None);
        let (work2, polls2, drops2) = work(false, None);
        let wake1 = Arc::new(WakeCount(AtomicUsize::new(0)));
        let wake2 = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker1 = context(&wake1);
        let waker2 = context(&wake2);
        let mut cx1 = Context::from_waker(&waker1);
        let mut cx2 = Context::from_waker(&waker2);
        {
            let mut f1 = pin!(b.supervise(work1));
            let mut f2 = pin!(b2.supervise(work2));
            assert_eq!(f1.as_mut().poll(&mut cx1), Poll::Pending);
            assert_eq!(f2.as_mut().poll(&mut cx2), Poll::Pending);
            c.cancel();
            assert!(wake1.0.load(Ordering::SeqCst) > 0);
            assert!(wake2.0.load(Ordering::SeqCst) > 0);
            assert_eq!(
                f1.as_mut().poll(&mut cx1),
                Poll::Ready(Err(BudgetError::Cancelled))
            );
            assert_eq!(
                f2.as_mut().poll(&mut cx2),
                Poll::Ready(Err(BudgetError::Cancelled))
            );
        }
        assert_eq!(
            (polls1.get(), polls2.get(), drops1.get(), drops2.get()),
            (1, 1, 1, 1)
        );
        let (late, polls, drops) = work(true, None);
        assert_eq!(b.supervise(late).await, Err(BudgetError::Cancelled));
        assert_eq!((polls.get(), drops.get()), (0, 1));
        Ok(())
    })
}

#[test]
fn paused_time_uses_same_deadline_across_send_and_read_without_reset() -> TestResult {
    runtime()?.block_on(async {
        let b = AttemptBudget::new(
            Instant::now() + Duration::from_millis(100),
            Cancellation::new(),
        )?;
        let deadline = b.deadline();
        let (send, polls, drops) = work(true, None);
        assert_eq!(b.supervise(send).await, Ok(7));
        assert_eq!((polls.get(), drops.get()), (1, 1));
        tokio::time::advance(Duration::from_millis(60)).await;
        let (read, polls, drops) = work(false, None);
        let wake = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker = context(&wake);
        let mut cx = Context::from_waker(&waker);
        {
            let mut future = pin!(b.supervise(read));
            assert_eq!(future.as_mut().poll(&mut cx), Poll::Pending);
            let before = wake.0.load(Ordering::SeqCst);
            let remaining = tokio::time::Instant::from_std(deadline)
                .saturating_duration_since(tokio::time::Instant::now());
            tokio::time::advance(remaining + Duration::from_millis(1)).await;
            // Assert actual timer wake before manually polling the owner again.
            assert!(wake.0.load(Ordering::SeqCst) > before);
            assert_eq!(polls.get(), 1);
            assert_eq!(
                future.as_mut().poll(&mut cx),
                Poll::Ready(Err(BudgetError::Deadline))
            );
        }
        assert_eq!(b.deadline(), deadline);
        assert_eq!((polls.get(), drops.get()), (1, 1));
        Ok(())
    })
}

#[test]
fn dropping_outer_future_releases_pending_work_without_cancelling_other_owners() -> TestResult {
    runtime()?.block_on(async {
        let c = Cancellation::new();
        let b = budget(c.clone())?;
        let (work, polls, drops) = work(false, None);
        let wake = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker = context(&wake);
        let mut cx = Context::from_waker(&waker);
        {
            let mut future = pin!(b.supervise(work));
            assert_eq!(future.as_mut().poll(&mut cx), Poll::Pending);
        }
        assert_eq!((polls.get(), drops.get()), (1, 1));
        assert!(!c.is_cancelled());
        b.check()?;
        Ok(())
    })
}

#[test]
fn session_clock_extends_no_auth_deadline_and_shares_cancellation() -> TestResult {
    let cancel = Cancellation::new();
    let auth_deadline = Instant::now() + Duration::from_secs(5);
    let whole_deadline = Instant::now() + Duration::from_secs(20);
    let auth = AttemptBudget::new(auth_deadline, cancel.clone())?;
    let session = SessionBudget::new(whole_deadline, cancel.clone())?;
    let copy = session.clone();
    assert_eq!(auth.deadline(), auth_deadline);
    assert_eq!(session.deadline(), whole_deadline);
    assert_eq!(copy.deadline(), whole_deadline);
    fn clock_check(clock: &impl BudgetClock) -> Result<Duration, BudgetError> {
        clock.check()?;
        clock.remaining()
    }
    assert!(clock_check(&auth)? <= Duration::from_secs(5));
    assert!(clock_check(&session)? <= Duration::from_secs(20));
    for invalid in [Instant::now(), Instant::now() + Duration::from_secs(31)] {
        assert!(matches!(
            SessionBudget::new(invalid, cancel.clone()),
            Err(BudgetError::InvalidDeadline)
        ));
    }
    cancel.cancel();
    assert_eq!(clock_check(&auth), Err(BudgetError::Cancelled));
    assert_eq!(clock_check(&session), Err(BudgetError::Cancelled));
    assert_eq!(clock_check(&copy), Err(BudgetError::Cancelled));
    Ok(())
}

#[test]
fn session_supervisor_refuses_cancelled_or_expired_without_poll() -> TestResult {
    let cancel = Cancellation::new();
    let mut session = SessionBudget::new(Instant::now() + Duration::from_secs(20), cancel.clone())?;
    cancel.cancel();
    let wake = Arc::new(WakeCount(AtomicUsize::new(0)));
    let waker = context(&wake);
    let mut cx = Context::from_waker(&waker);
    for error in [BudgetError::Cancelled, BudgetError::Deadline] {
        if error == BudgetError::Deadline {
            session.inner.cancellation = Cancellation::new();
            session.inner.deadline = Instant::now();
        }
        let (work, polls, drops) = work(true, None);
        {
            let mut future = pin!(BudgetClock::supervise(&session, work));
            assert_eq!(future.as_mut().poll(&mut cx), Poll::Ready(Err(error)));
        }
        assert_eq!((polls.get(), drops.get()), (0, 1));
    }
    Ok(())
}

#[test]
fn session_pending_work_uses_declared_deadline_and_is_dropped() -> TestResult {
    runtime()?.block_on(async {
        let deadline = Instant::now() + Duration::from_secs(20);
        let session = SessionBudget::new(deadline, Cancellation::new())?;
        let (work, polls, drops) = work(false, None);
        let wake = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker = context(&wake);
        let mut cx = Context::from_waker(&waker);
        {
            let mut future = pin!(session.supervise(work));
            assert_eq!(future.as_mut().poll(&mut cx), Poll::Pending);
            tokio::time::advance(Duration::from_secs(21)).await;
            assert!(wake.0.load(Ordering::SeqCst) > 0);
            assert_eq!(
                future.as_mut().poll(&mut cx),
                Poll::Ready(Err(BudgetError::Deadline))
            );
        }
        assert_eq!(session.deadline(), deadline);
        assert_eq!((polls.get(), drops.get()), (1, 1));
        Ok(())
    })
}

#[test]
fn consuming_auth_budget_preserves_cancellation_and_refuses_stale_transition() -> TestResult {
    let cancellation = Cancellation::new();
    let whole_deadline = Instant::now() + Duration::from_secs(20);
    let auth = budget(cancellation.clone())?;
    let session = auth.into_session(whole_deadline)?;
    assert_eq!(session.deadline(), whole_deadline);
    cancellation.cancel();
    assert_eq!(session.check(), Err(BudgetError::Cancelled));
    assert!(matches!(
        budget(cancellation)?.into_session(whole_deadline),
        Err(BudgetError::Cancelled)
    ));
    let mut expired = budget(Cancellation::new())?;
    expired.deadline = Instant::now();
    assert!(matches!(
        expired.into_session(whole_deadline),
        Err(BudgetError::Deadline)
    ));
    assert!(matches!(
        budget(Cancellation::new())?.into_session(Instant::now() + Duration::from_secs(31)),
        Err(BudgetError::InvalidDeadline)
    ));
    Ok(())
}
