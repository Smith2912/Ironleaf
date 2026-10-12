//! Private child custody. A slot is released only after confirmed successful reap.
use std::{
    path::Path,
    sync::{
        Arc, Condvar, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
const CAPACITY: usize = 4;
const QUANTUM: Duration = Duration::from_millis(25);
const MAXIMUM_POLLS: usize = 512;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DummyMode {
    ImmediateExit,
    Crash,
    Wait,
    IgnoreTerm,
    BlockedDescendant,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerError {
    UnsupportedPlatform,
    ContainmentUnavailable,
    InvalidDeadline,
    Capacity,
    Shutdown,
    Poisoned,
    Launch,
    Thread,
    Backend,
    Unreaped,
}
impl std::fmt::Display for WorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for WorkerError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitSummary {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeCause {
    Exit,
    Crash,
    Deadline,
    Cancel,
    Shutdown,
    PollBudget,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerOutcome {
    pub cause: OutcomeCause,
    pub exit: ExitSummary,
}
pub(crate) trait Worker: Send {
    /// Readiness-channel polling does not wait. OS observation/write may block;
    /// false means readiness pending, true means fixed GO was written once.
    fn arm(&mut self) -> Result<bool, WorkerError>;
    fn try_reap(&mut self) -> Result<Option<ExitSummary>, WorkerError>;
    fn terminate_whole(&mut self) -> Result<(), WorkerError>;
    fn reap(&mut self) -> Result<ExitSummary, WorkerError>;
    fn verify_empty(&mut self) -> Result<(), WorkerError>;
}
struct Shared {
    occupied: AtomicU8,
    poisoned: AtomicBool,
    registry: Mutex<Registry>,
}
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
impl Shared {
    fn new() -> Self {
        Self {
            occupied: AtomicU8::new(0),
            poisoned: AtomicBool::new(false),
            registry: Mutex::new(Registry {
                shutdown: false,
                controls: std::array::from_fn(|_| None),
            }),
        }
    }
}
struct Registry {
    shutdown: bool,
    controls: [Option<Weak<Control>>; CAPACITY],
}
struct Control {
    shared: Arc<Shared>,
    signal: Mutex<Signal>,
    wake: Condvar,
    join: Mutex<Option<JoinHandle<()>>>,
}
struct Signal {
    cancel: bool,
    shutdown: bool,
    done: Option<Result<WorkerOutcome, WorkerError>>,
}
fn lock<'a, T>(mutex: &'a Mutex<T>, shared: &Shared) -> std::sync::MutexGuard<'a, T> {
    mutex.lock().unwrap_or_else(|error| {
        // Recovery is cleanup-only. The permanent latch refuses every new start.
        shared.poisoned.store(true, Ordering::Release);
        error.into_inner()
    })
}
impl Control {
    fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            signal: Mutex::new(Signal {
                cancel: false,
                shutdown: false,
                done: None,
            }),
            wake: Condvar::new(),
            join: Mutex::new(None),
        }
    }
    fn cancel(&self, shutdown: bool) {
        let mut signal = lock(&self.signal, &self.shared);
        if shutdown {
            signal.shutdown = true;
        } else {
            signal.cancel = true;
        }
        self.wake.notify_all();
    }
    fn stop(&self, deadline: Instant) -> Option<OutcomeCause> {
        let signal = lock(&self.signal, &self.shared);
        if signal.shutdown || self.shared.poisoned.load(Ordering::Acquire) {
            Some(OutcomeCause::Shutdown)
        } else if signal.cancel {
            Some(OutcomeCause::Cancel)
        } else if Instant::now() >= deadline {
            Some(OutcomeCause::Deadline)
        } else {
            None
        }
    }
    fn finish(&self, result: Result<WorkerOutcome, WorkerError>) {
        lock(&self.signal, &self.shared).done = Some(result);
        self.wake.notify_all();
    }
    fn wait(&self) -> Result<WorkerOutcome, WorkerError> {
        // Shared join ownership serializes concurrent shutdown/owner wait. A
        // successful join is a stronger boundary than merely observing done.
        let mut join = lock(&self.join, &self.shared);
        if let Some(handle) = join.take() {
            if handle.join().is_err() {
                self.shared.poisoned.store(true, Ordering::Release);
                self.finish(Err(WorkerError::Thread));
                return Err(WorkerError::Thread);
            }
        }
        drop(join);
        let mut signal = lock(&self.signal, &self.shared);
        while signal.done.is_none() {
            signal = self.wake.wait(signal).unwrap_or_else(|error| {
                self.shared.poisoned.store(true, Ordering::Release);
                error.into_inner()
            });
        }
        signal.done.ok_or(WorkerError::Thread)?
    }
}
struct Lease {
    shared: Arc<Shared>,
    index: usize,
    released: bool,
}
impl Lease {
    fn release(&mut self) {
        if !self.released {
            self.shared
                .occupied
                .fetch_and(!(1 << self.index), Ordering::AcqRel);
            self.released = true;
        }
    }
}
struct ChildGuard {
    worker: Box<dyn Worker + Send>,
    lease: Lease,
    reaped: bool,
    cleanup_attempted: bool,
}
impl ChildGuard {
    fn poison(&self) {
        self.lease.shared.poisoned.store(true, Ordering::Release);
    }
    fn confirm(&mut self, exit: ExitSummary) -> Result<ExitSummary, WorkerError> {
        if self.worker.verify_empty().is_err() {
            self.poison();
            self.cleanup_attempted = true;
            return Err(WorkerError::Unreaped);
        }
        self.reaped = true;
        self.lease.release();
        Ok(exit)
    }
    fn observed(&mut self) -> Result<Option<ExitSummary>, WorkerError> {
        match self.worker.try_reap() {
            Ok(Some(exit)) => self.confirm(exit).map(Some),
            Ok(None) => Ok(None),
            Err(error) => {
                self.poison();
                Err(error)
            }
        }
    }
    fn terminate_reap(&mut self) -> Result<ExitSummary, WorkerError> {
        self.cleanup_attempted = true;
        if self.worker.terminate_whole().is_err() {
            self.poison();
            // A failed kill permanently quarantines this charged slot even if
            // a concurrent natural exit can subsequently be reaped and proved
            // empty. Record cleanup to avoid retrying it, but never release.
            if let Ok(Some(_)) = self.worker.try_reap() {
                if self.worker.verify_empty().is_ok() {
                    self.reaped = true;
                    return Err(WorkerError::Backend);
                }
            }
            return Err(WorkerError::Unreaped);
        }
        let exit = match self.worker.reap() {
            Ok(exit) => exit,
            Err(_) => {
                self.poison();
                return Err(WorkerError::Unreaped);
            }
        };
        self.confirm(exit)
    }
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !self.reaped && !self.cleanup_attempted {
            let _ = self.terminate_reap();
        }
    }
}
/// Four charged slots shared by every pool in this loaded crate. This is not a
/// host-global limit. One controller lifecycle: shutdown/drop is permanent across
/// new pools, as is containment poison. No child/PID adoption or reset exists.
pub struct WorkerPool {
    shared: Arc<Shared>,
}
impl Default for WorkerPool {
    fn default() -> Self {
        Self::new()
    }
}
impl WorkerPool {
    pub fn new() -> Self {
        Self {
            shared: SHARED.get_or_init(|| Arc::new(Shared::new())).clone(),
        }
    }
    pub fn start(
        &self,
        path: &Path,
        mode: DummyMode,
        deadline: Instant,
    ) -> Result<OwnedAttempt, WorkerError> {
        let now = Instant::now();
        if deadline <= now || deadline.duration_since(now) > Duration::from_secs(12) {
            return Err(WorkerError::InvalidDeadline);
        }
        let spec = crate::platform::validate(path, mode, deadline)?;
        self.start_with(deadline, || crate::platform::launch(spec))
    }
    fn start_with(
        &self,
        deadline: Instant,
        launch: impl FnOnce() -> Result<Box<dyn Worker + Send>, WorkerError>,
    ) -> Result<OwnedAttempt, WorkerError> {
        let mut registry = lock(&self.shared.registry, &self.shared);
        if registry.shutdown {
            return Err(WorkerError::Shutdown);
        }
        if self.shared.poisoned.load(Ordering::Acquire) {
            return Err(WorkerError::Poisoned);
        }
        if Instant::now() >= deadline {
            return Err(WorkerError::InvalidDeadline);
        }
        let mut bits = self.shared.occupied.load(Ordering::Acquire);
        let mut index = None;
        for _ in 0..16 {
            let available = (0..CAPACITY)
                .find(|i| bits & (1 << i) == 0)
                .ok_or(WorkerError::Capacity)?;
            match self.shared.occupied.compare_exchange(
                bits,
                bits | (1 << available),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    index = Some(available);
                    break;
                }
                Err(actual) => bits = actual,
            }
        }
        let index = index.ok_or(WorkerError::Capacity)?;
        let lease = Lease {
            shared: self.shared.clone(),
            index,
            released: false,
        };
        let control = Arc::new(Control::new(self.shared.clone()));
        registry.controls[index] = Some(Arc::downgrade(&control));
        if self.shared.poisoned.load(Ordering::Acquire) || Instant::now() >= deadline {
            let mut lease = lease;
            lease.release();
            return Err(if self.shared.poisoned.load(Ordering::Acquire) {
                WorkerError::Poisoned
            } else {
                WorkerError::InvalidDeadline
            });
        }
        // Serialize launch/registration with shutdown. Synchronous validation,
        // spawn or OS calls may block; this is no hard-wall preemption guarantee.
        let worker = match launch() {
            Ok(worker) => worker,
            Err(error) => {
                let mut lease = lease;
                if error != WorkerError::Unreaped {
                    lease.release();
                } else {
                    self.shared.poisoned.store(true, Ordering::Release);
                }
                return Err(error);
            }
        };
        let guard = ChildGuard {
            worker,
            lease,
            reaped: false,
            cleanup_attempted: false,
        };
        let worker_control = control.clone();
        let handle = thread::Builder::new()
            .name("attempt-watch".into())
            .spawn(move || run(guard, worker_control, deadline))
            .map_err(|_| WorkerError::Thread)?;
        *lock(&control.join, &control.shared) = Some(handle);
        drop(registry);
        Ok(OwnedAttempt { control })
    }
    /// Permanently refuses new starts, wakes all registered attempts and joins
    /// their supervisors. Unreaped errors retain capacity; no PID adoption/retry.
    pub fn shutdown(&self) -> Result<(), WorkerError> {
        let controls = {
            let mut registry = lock(&self.shared.registry, &self.shared);
            registry.shutdown = true;
            std::array::from_fn::<_, CAPACITY, _>(|i| {
                registry.controls[i].as_ref().and_then(Weak::upgrade)
            })
        };
        for control in controls.iter().flatten() {
            control.cancel(true);
        }
        let mut error = None;
        for control in controls.iter().flatten() {
            if let Err(e) = control.wait() {
                error.get_or_insert(e);
            }
        }
        if let Some(error) = error {
            Err(error)
        } else if self.shared.occupied.load(Ordering::Acquire) != 0 {
            Err(WorkerError::Unreaped)
        } else if self.shared.poisoned.load(Ordering::Acquire) {
            Err(WorkerError::Poisoned)
        } else {
            Ok(())
        }
    }
}
impl Drop for WorkerPool {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
/// Drop requests cancellation and awaits supervisor completion/kill/reap. This
/// may block on OS operations; no log/stdout/secret bytes are exported.
pub struct OwnedAttempt {
    control: Arc<Control>,
}
impl OwnedAttempt {
    pub fn cancel(&self) {
        self.control.cancel(false);
    }
    pub fn wait(self) -> Result<WorkerOutcome, WorkerError> {
        self.control.wait()
    }
}
impl Drop for OwnedAttempt {
    fn drop(&mut self) {
        self.cancel();
        let _ = self.control.wait();
    }
}
fn run(mut child: ChildGuard, control: Arc<Control>, deadline: Instant) {
    let mut result = (|| {
        if let Some(cause) = control.stop(deadline) {
            return child
                .terminate_reap()
                .map(|exit| WorkerOutcome { cause, exit });
        }
        let mut armed = false;
        for _ in 0..MAXIMUM_POLLS {
            if let Some(cause) = control.stop(deadline) {
                return child
                    .terminate_reap()
                    .map(|exit| WorkerOutcome { cause, exit });
            }
            if !armed {
                armed = child.worker.arm()?;
            }
            if let Some(exit) = child.observed()? {
                return Ok(WorkerOutcome {
                    cause: if exit.code == Some(0) {
                        OutcomeCause::Exit
                    } else {
                        OutcomeCause::Crash
                    },
                    exit,
                });
            }
            let signal = lock(&control.signal, &control.shared);
            if !signal.cancel && !signal.shutdown {
                let remaining = deadline
                    .saturating_duration_since(Instant::now())
                    .min(QUANTUM);
                let _guard = control
                    .wake
                    .wait_timeout(signal, remaining)
                    .unwrap_or_else(|error| {
                        control.shared.poisoned.store(true, Ordering::Release);
                        error.into_inner()
                    });
            }
        }
        child.terminate_reap().map(|exit| WorkerOutcome {
            cause: OutcomeCause::PollBudget,
            exit,
        })
    })();
    // Drop performs cleanup before completion is exposed even after arm/poll
    // error. Any failed reap keeps the slot quarantined rather than reusable.
    if result.is_err() && !child.reaped && !child.cleanup_attempted {
        if let Err(error) = child.terminate_reap() {
            result = Err(error);
        }
    }
    drop(child);
    control.finish(result);
}
#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
