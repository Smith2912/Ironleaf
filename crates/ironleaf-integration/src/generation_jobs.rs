//! Original synchronous bounded generation staging with explicit session custody.
use std::sync::atomic::{AtomicU64, Ordering};

use crate::session::{SessionError, WorldSession};
use ironleaf_model::ChunkPos;
use ironleaf_storage::host::HostStore;
use ironleaf_world::{
    ChunkSnapshot,
    generation::{GenerationError, GenerationLimits, GenerationSpec, generate_chunk},
};

static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationJobLimits {
    pub maximum_jobs: usize,
    pub maximum_staged_entries: usize,
    pub maximum_entries_per_job: usize,
    pub maximum_draws_per_job: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationWorkCredits {
    pub samples: usize,
    pub draws: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationStageReport {
    pub samples: usize,
    pub draws: usize,
    pub entries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationCancellationReport {
    pub jobs: usize,
    pub staged_entries: usize,
}

/// Process-local unique issuance; fields are private and IDs never wrap/reuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationJobToken {
    id: u64,
}
impl GenerationJobToken {
    pub fn id(self) -> u64 {
        self.id
    }
}

#[derive(Debug)]
pub enum GenerationJobError {
    InvalidLimits,
    AllocationCapacity,
    JobCapacity,
    DuplicatePosition,
    IdExhausted,
    UnknownJob,
    AlreadyStaged,
    NotStaged,
    WorkLimit,
    EntryCapacity,
    Invariant,
    Session(SessionError),
    Generation(GenerationError),
}

#[must_use = "recover the session from failed scheduler construction"]
#[derive(Debug)]
pub struct GenerationSchedulerBuildError {
    pub session: WorldSession,
    pub error: GenerationJobError,
}

#[must_use = "recover the scheduler to retain pending work and dirty residents"]
#[derive(Debug)]
pub struct GenerationFinishBlocked {
    pub scheduler: GenerationScheduler,
}

#[derive(Debug)]
pub struct GenerationSessionAccess<'a> {
    pub cancellation: GenerationCancellationReport,
    pub session: &'a mut WorldSession,
}

#[derive(Debug)]
enum JobState {
    Pending(GenerationSpec),
    Staged {
        snapshot: ChunkSnapshot,
        report: GenerationStageReport,
    },
}
#[derive(Debug)]
struct Job {
    token: GenerationJobToken,
    position: ChunkPos,
    state: JobState,
}

#[must_use = "finish or explicitly cancel jobs and resolve dirty session custody"]
#[derive(Debug)]
pub struct GenerationScheduler {
    session: WorldSession,
    jobs: Vec<Job>,
    limits: GenerationJobLimits,
    staged_entries: usize,
}

impl GenerationScheduler {
    // Preserve the consumed owner inline; no additional shutdown/error allocation.
    #[allow(clippy::result_large_err)]
    pub fn new(
        session: WorldSession,
        limits: GenerationJobLimits,
    ) -> Result<Self, GenerationSchedulerBuildError> {
        if limits.maximum_jobs == 0 || limits.maximum_draws_per_job < 256 {
            return Err(GenerationSchedulerBuildError {
                session,
                error: GenerationJobError::InvalidLimits,
            });
        }
        let mut jobs = Vec::new();
        if jobs.try_reserve_exact(limits.maximum_jobs).is_err() {
            return Err(GenerationSchedulerBuildError {
                session,
                error: GenerationJobError::AllocationCapacity,
            });
        }
        Ok(Self {
            session,
            jobs,
            limits,
            staged_entries: 0,
        })
    }

    pub fn session(&self) -> &WorldSession {
        &self.session
    }
    pub fn job_count(&self) -> usize {
        self.jobs.len()
    }
    pub fn staged_entries(&self) -> usize {
        self.staged_entries
    }

    fn index(&self, token: GenerationJobToken) -> Result<usize, GenerationJobError> {
        self.jobs
            .iter()
            .position(|job| job.token == token)
            .ok_or(GenerationJobError::UnknownJob)
    }

    /// No disk read or generation; coordinate exclusivity includes staged jobs.
    pub fn admit(
        &mut self,
        spec: GenerationSpec,
    ) -> Result<GenerationJobToken, GenerationJobError> {
        if self.jobs.iter().any(|job| job.position == spec.position) {
            return Err(GenerationJobError::DuplicatePosition);
        }
        if self.jobs.len() >= self.limits.maximum_jobs {
            return Err(GenerationJobError::JobCapacity);
        }
        self.session
            .creation_entry_capacity(spec.position)
            .map_err(GenerationJobError::Session)?;
        #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
        let id = NEXT_JOB_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                next.checked_add(1)
            })
            .map_err(|_| GenerationJobError::IdExhausted)?;
        let token = GenerationJobToken { id };
        self.jobs.push(Job {
            token,
            position: spec.position,
            state: JobState::Pending(spec),
        });
        Ok(token)
    }

    /// Synchronous full generation. Reserved worst-case credits are not refunded.
    pub fn stage(
        &mut self,
        token: GenerationJobToken,
        credits: &mut GenerationWorkCredits,
    ) -> Result<GenerationStageReport, GenerationJobError> {
        let index = self.index(token)?;
        let spec = match &self.jobs[index].state {
            JobState::Pending(spec) => *spec,
            JobState::Staged { .. } => return Err(GenerationJobError::AlreadyStaged),
        };
        let capacity = self
            .session
            .creation_entry_capacity(spec.position)
            .map_err(GenerationJobError::Session)?;
        let remaining = self
            .limits
            .maximum_staged_entries
            .checked_sub(self.staged_entries)
            .ok_or(GenerationJobError::Invariant)?;
        if credits.samples < 256 || credits.draws < self.limits.maximum_draws_per_job {
            return Err(GenerationJobError::WorkLimit);
        }
        credits.samples -= 256;
        credits.draws -= self.limits.maximum_draws_per_job;
        let generated = generate_chunk(
            spec,
            GenerationLimits {
                maximum_samples: 256,
                maximum_draws: self.limits.maximum_draws_per_job,
                maximum_entries: capacity
                    .min(remaining)
                    .min(self.limits.maximum_entries_per_job),
            },
        )
        .map_err(|error| {
            if error == GenerationError::EntryLimit {
                GenerationJobError::EntryCapacity
            } else {
                GenerationJobError::Generation(error)
            }
        })?;
        let entries = generated.snapshot.entries.len();
        let total = self
            .staged_entries
            .checked_add(entries)
            .ok_or(GenerationJobError::Invariant)?;
        if total > self.limits.maximum_staged_entries {
            return Err(GenerationJobError::Invariant);
        }
        let report = GenerationStageReport {
            samples: generated.samples,
            draws: generated.draws,
            entries,
        };
        self.jobs[index].state = JobState::Staged {
            snapshot: generated.snapshot,
            report,
        };
        self.staged_entries = total;
        Ok(report)
    }

    /// Failure retains the staged snapshot; success transfers dirty custody to session.
    pub fn commit(
        &mut self,
        token: GenerationJobToken,
    ) -> Result<GenerationStageReport, GenerationJobError> {
        let index = self.index(token)?;
        let (snapshot, report) = match &self.jobs[index].state {
            JobState::Pending(_) => return Err(GenerationJobError::NotStaged),
            JobState::Staged { snapshot, report } => (snapshot, *report),
        };
        let total = self
            .staged_entries
            .checked_sub(report.entries)
            .ok_or(GenerationJobError::Invariant)?;
        // One bounded transient copy allows create_snapshot's consuming API to fail
        // without losing the original stage. Ordinary Vec::clone is not used.
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(snapshot.entries.len())
            .map_err(|_| GenerationJobError::AllocationCapacity)?;
        entries.extend_from_slice(&snapshot.entries);
        let copy = ChunkSnapshot {
            position: snapshot.position,
            default_state: snapshot.default_state,
            entries,
        };
        self.session
            .create_snapshot(copy)
            .map_err(GenerationJobError::Session)?;
        self.jobs.remove(index);
        self.staged_entries = total;
        Ok(report)
    }

    pub fn cancel(
        &mut self,
        token: GenerationJobToken,
    ) -> Result<GenerationCancellationReport, GenerationJobError> {
        let index = self.index(token)?;
        let entries = match &self.jobs[index].state {
            JobState::Pending(_) => 0,
            JobState::Staged { report, .. } => report.entries,
        };
        let total = self
            .staged_entries
            .checked_sub(entries)
            .ok_or(GenerationJobError::Invariant)?;
        self.jobs.remove(index);
        self.staged_entries = total;
        Ok(GenerationCancellationReport {
            jobs: 1,
            staged_entries: entries,
        })
    }

    /// All job tokens become stale BEFORE any mutable session access is returned.
    pub fn cancel_all_and_session(&mut self) -> GenerationSessionAccess<'_> {
        let cancellation = GenerationCancellationReport {
            jobs: self.jobs.len(),
            staged_entries: self.staged_entries,
        };
        self.jobs.clear();
        self.staged_entries = 0;
        GenerationSessionAccess {
            cancellation,
            session: &mut self.session,
        }
    }

    // Return the entire blocked owner without allocating a box during shutdown.
    #[allow(clippy::result_large_err)]
    pub fn finish(self) -> Result<HostStore, GenerationFinishBlocked> {
        if !self.jobs.is_empty() {
            return Err(GenerationFinishBlocked { scheduler: self });
        }
        let Self {
            session,
            jobs,
            limits,
            staged_entries,
        } = self;
        match session.finish() {
            Ok(store) => Ok(store),
            Err(blocked) => Err(GenerationFinishBlocked {
                scheduler: Self {
                    session: blocked.session,
                    jobs,
                    limits,
                    staged_entries,
                },
            }),
        }
    }
}
