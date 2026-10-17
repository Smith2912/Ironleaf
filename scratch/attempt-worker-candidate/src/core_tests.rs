//! Original private mocks; no process launch, namespace, PID or OS containment proof.
use super::*;
fn test_lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
fn pool() -> WorkerPool {
    WorkerPool {
        shared: Arc::new(Shared::new()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Arm,
    Poll,
    Terminate,
    Reap,
    Verify,
}
#[derive(Default)]
struct Trace {
    events: Mutex<Vec<Event>>,
    wake: Condvar,
    successful_arms: std::sync::atomic::AtomicUsize,
}
struct Gate {
    state: Mutex<(bool, bool)>,
    wake: Condvar,
}
impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            wake: Condvar::new(),
        })
    }
    fn block(&self) {
        let mut state = test_lock(&self.state);
        state.0 = true;
        self.wake.notify_all();
        // A fixture failure cannot indefinitely strand a supervisor thread.
        let end = Instant::now() + Duration::from_secs(3);
        while !state.1 && Instant::now() < end {
            state = self
                .wake
                .wait_timeout(state, end.saturating_duration_since(Instant::now()))
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
    fn entered(&self) -> bool {
        let end = Instant::now() + Duration::from_secs(2);
        let mut state = test_lock(&self.state);
        while !state.0 && Instant::now() < end {
            state = self
                .wake
                .wait_timeout(state, end.saturating_duration_since(Instant::now()))
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        state.0
    }
    fn release(&self) {
        test_lock(&self.state).1 = true;
        self.wake.notify_all();
    }
}
struct Release(Arc<Gate>);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.release();
    }
}
struct Mock {
    trace: Arc<Trace>,
    natural: Option<ExitSummary>,
    fail: Option<Event>,
    gate: Option<(Event, Arc<Gate>)>,
    ready: Option<Arc<AtomicBool>>,
}
impl Mock {
    fn call(&self, event: Event) -> Result<(), WorkerError> {
        test_lock(&self.trace.events).push(event);
        self.trace.wake.notify_all();
        if let Some((stage, gate)) = &self.gate {
            if *stage == event {
                gate.block();
            }
        }
        if self.fail == Some(event) {
            Err(WorkerError::Backend)
        } else {
            Ok(())
        }
    }
}
const CLEAN_EXIT: ExitSummary = ExitSummary {
    code: Some(0),
    signal: None,
};
const KILLED: ExitSummary = ExitSummary {
    code: None,
    signal: Some(9),
};
impl Worker for Mock {
    fn arm(&mut self) -> Result<bool, WorkerError> {
        self.call(Event::Arm)?;
        let ready = self
            .ready
            .as_ref()
            .is_none_or(|ready| ready.load(Ordering::Acquire));
        if ready {
            self.trace.successful_arms.fetch_add(1, Ordering::AcqRel);
        }
        Ok(ready)
    }
    fn try_reap(&mut self) -> Result<Option<ExitSummary>, WorkerError> {
        self.call(Event::Poll)?;
        Ok(self.natural)
    }
    fn terminate_whole(&mut self) -> Result<(), WorkerError> {
        self.call(Event::Terminate)
    }
    fn reap(&mut self) -> Result<ExitSummary, WorkerError> {
        self.call(Event::Reap)?;
        Ok(KILLED)
    }
    fn verify_empty(&mut self) -> Result<(), WorkerError> {
        self.call(Event::Verify)
    }
}
fn mock(
    natural: Option<ExitSummary>,
    fail: Option<Event>,
    gate: Option<(Event, Arc<Gate>)>,
) -> (Box<dyn Worker + Send>, Arc<Trace>) {
    let trace = Arc::new(Trace::default());
    (
        Box::new(Mock {
            trace: trace.clone(),
            natural,
            fail,
            gate,
            ready: None,
        }),
        trace,
    )
}
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(2)
}
fn bits(pool: &WorkerPool) -> u8 {
    pool.shared.occupied.load(Ordering::Acquire)
}
fn events(trace: &Trace) -> Vec<Event> {
    test_lock(&trace.events).clone()
}

#[test]
fn natural_exit_and_crash_release_only_after_verification() -> Result<(), WorkerError> {
    for (exit, cause) in [
        (CLEAN_EXIT, OutcomeCause::Exit),
        (
            ExitSummary {
                code: None,
                signal: Some(11),
            },
            OutcomeCause::Crash,
        ),
    ] {
        let pool = pool();
        let (worker, trace) = mock(Some(exit), None, None);
        let result = pool.start_with(deadline(), || Ok(worker))?.wait()?;
        assert_eq!(result, WorkerOutcome { cause, exit });
        assert_eq!(events(&trace), [Event::Arm, Event::Poll, Event::Verify]);
        assert_eq!(bits(&pool), 0);
        pool.shutdown()?;
    }
    Ok(())
}

#[test]
fn deadline_cancel_drop_and_parent_shutdown_join_cleanup() -> Result<(), WorkerError> {
    for cause in [
        OutcomeCause::Deadline,
        OutcomeCause::Cancel,
        OutcomeCause::Shutdown,
    ] {
        let pool = pool();
        let (worker, trace) = mock(None, None, None);
        // Admit a valid future deadline; the stalled mock has no natural exit,
        // so only the supervisor's monotonic deadline triggers termination.
        let end = if cause == OutcomeCause::Deadline {
            Instant::now() + Duration::from_millis(30)
        } else {
            deadline()
        };
        let attempt = pool.start_with(end, || Ok(worker))?;
        if cause == OutcomeCause::Cancel {
            attempt.cancel();
        }
        if cause == OutcomeCause::Shutdown {
            pool.shutdown()?;
        }
        assert_eq!(attempt.wait()?.cause, cause);
        let calls = events(&trace);
        assert!(calls.ends_with(&[Event::Terminate, Event::Reap, Event::Verify]));
        assert_eq!(bits(&pool), 0);
    }
    let pool = pool();
    let (worker, trace) = mock(None, None, None);
    {
        let _owner = pool.start_with(deadline(), || Ok(worker))?;
    }
    assert!(events(&trace).ends_with(&[Event::Terminate, Event::Reap, Event::Verify]));
    assert_eq!(bits(&pool), 0);
    Ok(())
}

#[test]
fn unready_arm_retains_custody_until_cancel_can_be_processed() -> Result<(), WorkerError> {
    let pool = pool();
    let trace = Arc::new(Trace::default());
    let ready = Arc::new(AtomicBool::new(false));
    let worker = Box::new(Mock {
        trace: trace.clone(),
        natural: None,
        fail: None,
        gate: None,
        ready: Some(ready.clone()),
    });
    let attempt = pool.start_with(deadline(), || Ok(worker))?;
    let end = Instant::now() + Duration::from_secs(1);
    let mut calls = test_lock(&trace.events);
    while calls.is_empty() && Instant::now() < end {
        calls = trace
            .wake
            .wait_timeout(calls, end.saturating_duration_since(Instant::now()))
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
    }
    assert!(!calls.is_empty());
    // Early-exit polling remains necessary before the worker is ready.
    assert!(
        calls
            .iter()
            .all(|event| matches!(event, Event::Arm | Event::Poll))
    );
    drop(calls);
    assert_eq!(bits(&pool), 1);
    attempt.cancel();
    assert_eq!(attempt.wait()?.cause, OutcomeCause::Cancel);
    assert!(!ready.load(Ordering::Acquire));
    assert_eq!(trace.successful_arms.load(Ordering::Acquire), 0);
    assert!(events(&trace).ends_with(&[Event::Terminate, Event::Reap, Event::Verify]));
    assert_eq!(bits(&pool), 0);
    Ok(())
}

#[test]
fn four_slots_refuse_fifth_before_launch_and_recover() -> Result<(), WorkerError> {
    let pool = pool();
    let mut owners = Vec::new();
    for _ in 0..4 {
        let (worker, _) = mock(None, None, None);
        owners.push(pool.start_with(deadline(), || Ok(worker))?);
    }
    let called = AtomicBool::new(false);
    let refusal = pool.start_with(deadline(), || {
        called.store(true, Ordering::Release);
        Err(WorkerError::Launch)
    });
    assert_eq!(refusal.err(), Some(WorkerError::Capacity));
    assert!(!called.load(Ordering::Acquire));
    assert_eq!(bits(&pool), 15);
    for owner in &owners {
        owner.cancel();
    }
    for owner in owners {
        assert_eq!(owner.wait()?.cause, OutcomeCause::Cancel);
    }
    assert_eq!(bits(&pool), 0);
    let (worker, _) = mock(Some(CLEAN_EXIT), None, None);
    assert_eq!(
        pool.start_with(deadline(), || Ok(worker))?.wait()?.cause,
        OutcomeCause::Exit
    );
    Ok(())
}

#[test]
fn terminate_reap_and_verify_each_hold_capacity_until_empty_confirmed() -> Result<(), WorkerError> {
    for stage in [Event::Terminate, Event::Reap, Event::Verify] {
        let pool = pool();
        let gate = Gate::new();
        let release = Release(gate.clone());
        let (worker, _) = mock(None, None, Some((stage, gate.clone())));
        let attempt = pool.start_with(deadline(), || Ok(worker))?;
        attempt.cancel();
        assert!(gate.entered());
        assert_eq!(bits(&pool), 1);
        assert!(!pool.shared.poisoned.load(Ordering::Acquire));
        drop(release);
        assert_eq!(attempt.wait()?.cause, OutcomeCause::Cancel);
        assert_eq!(bits(&pool), 0);
    }
    Ok(())
}

#[test]
fn cleanup_failure_quarantines_slot_and_poisons_entire_pool() -> Result<(), WorkerError> {
    for stage in [Event::Terminate, Event::Reap, Event::Verify] {
        let pool = pool();
        let (worker, trace) = mock(None, Some(stage), None);
        let attempt = pool.start_with(deadline(), || Ok(worker))?;
        attempt.cancel();
        assert_eq!(attempt.wait().err(), Some(WorkerError::Unreaped));
        assert_eq!(bits(&pool), 1);
        assert!(pool.shared.poisoned.load(Ordering::Acquire));
        let called = AtomicBool::new(false);
        assert_eq!(
            pool.start_with(deadline(), || {
                called.store(true, Ordering::Release);
                Err(WorkerError::Launch)
            })
            .err(),
            Some(WorkerError::Poisoned)
        );
        assert!(!called.load(Ordering::Acquire));
        assert_eq!(events(&trace).iter().filter(|e| **e == stage).count(), 1);
        assert_eq!(pool.shutdown(), Err(WorkerError::Unreaped));
    }
    Ok(())
}

#[test]
fn arm_poll_and_launch_errors_preserve_cleanup_and_failure_policy() -> Result<(), WorkerError> {
    for stage in [Event::Arm, Event::Poll] {
        let pool = pool();
        let (worker, trace) = mock(None, Some(stage), None);
        assert_eq!(
            pool.start_with(deadline(), || Ok(worker))?.wait().err(),
            Some(WorkerError::Backend)
        );
        assert!(events(&trace).ends_with(&[Event::Terminate, Event::Reap, Event::Verify]));
        assert_eq!(bits(&pool), 0);
        assert_eq!(
            pool.shared.poisoned.load(Ordering::Acquire),
            stage == Event::Poll
        );
    }
    let pool = pool();
    assert_eq!(
        pool.start_with(deadline(), || Err(WorkerError::Launch))
            .err(),
        Some(WorkerError::Launch)
    );
    assert_eq!(bits(&pool), 0);
    assert!(!pool.shared.poisoned.load(Ordering::Acquire));
    assert_eq!(
        pool.start_with(deadline(), || Err(WorkerError::Unreaped))
            .err(),
        Some(WorkerError::Unreaped)
    );
    assert_eq!(bits(&pool), 1);
    assert!(pool.shared.poisoned.load(Ordering::Acquire));
    Ok(())
}

#[test]
fn closure_owned_guard_drop_cleans_up_before_releasing_slot() {
    // Directly exercise the guard dropped when a not-started supervisor closure
    // loses ownership. This does not claim an actual OS thread-spawn failure.
    for fail in [None, Some(Event::Verify)] {
        let pool = pool();
        pool.shared.occupied.store(1, Ordering::Release);
        let (worker, trace) = mock(None, fail, None);
        {
            let _guard = ChildGuard {
                worker,
                lease: Lease {
                    shared: pool.shared.clone(),
                    index: 0,
                    released: false,
                },
                reaped: false,
                cleanup_attempted: false,
            };
        }
        assert_eq!(
            events(&trace),
            [Event::Terminate, Event::Reap, Event::Verify]
        );
        assert_eq!(bits(&pool), if fail.is_none() { 0 } else { 1 });
        assert_eq!(pool.shared.poisoned.load(Ordering::Acquire), fail.is_some());
    }
}

#[test]
fn failed_kill_keeps_charge_even_when_later_observation_confirms_exit() {
    let pool = pool();
    pool.shared.occupied.store(1, Ordering::Release);
    let (worker, trace) = mock(Some(CLEAN_EXIT), Some(Event::Terminate), None);
    {
        let mut guard = ChildGuard {
            worker,
            lease: Lease {
                shared: pool.shared.clone(),
                index: 0,
                released: false,
            },
            reaped: false,
            cleanup_attempted: false,
        };
        assert_eq!(guard.terminate_reap(), Err(WorkerError::Backend));
        assert_eq!(
            events(&trace),
            [Event::Terminate, Event::Poll, Event::Verify]
        );
        assert_eq!(bits(&pool), 1);
        assert!(pool.shared.poisoned.load(Ordering::Acquire));
    }
    // Later confirmed exit is cleanup evidence, not permission to reclaim a
    // slot whose termination failed. Guard drop must not repeat cleanup.
    assert_eq!(
        events(&trace),
        [Event::Terminate, Event::Poll, Event::Verify]
    );
    assert_eq!(bits(&pool), 1);
    let sharing_pool = WorkerPool {
        shared: pool.shared.clone(),
    };
    let called = AtomicBool::new(false);
    assert_eq!(
        sharing_pool
            .start_with(deadline(), || {
                called.store(true, Ordering::Release);
                Err(WorkerError::Launch)
            })
            .err(),
        Some(WorkerError::Poisoned)
    );
    assert!(!called.load(Ordering::Acquire));
    assert_eq!(bits(&sharing_pool), 1);
}
