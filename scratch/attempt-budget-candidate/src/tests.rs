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
