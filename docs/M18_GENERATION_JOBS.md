# Bounded original generation jobs

`GenerationScheduler` owns one `WorldSession`, a fallibly pre-reserved job vector
and staged-entry accounting. It provides no sockets, threads, clock, background
execution or vanilla terrain claim. Stage performs the complete original M16
generator synchronously; caller credits do not provide preemption or a wall-time
deadline. Authentication remains separate and failclosed.

`GenerationJobLimits` contains maximum_jobs, maximum_staged_entries,
maximum_entries_per_job and maximum_draws_per_job. Constructor limits require at
least one job slot and at least256 draws per job; zero entry limits allow empty
generation. `new(session, limits)` returns either the scheduler or
`GenerationSchedulerBuildError { session, error }`, retaining the consumed session
on invalid limits or allocation failure. Job storage reserves the configured slot
count fallibly before admission; actual allocator over-reservation is not a quota.

`admit(spec)` checks duplicate coordinates across pending AND staged jobs, job
capacity, and the session's read-only resident admission preflight. It performs
no I/O or generation. Invalid generation ranges are diagnosed later during stage.
Private `GenerationJobToken` values expose only a read-only `id()`. IDs use a
process-wide AtomicU64 checked increment, never zero or reused, so foreign scheduler
tokens also return UnknownJob. Exhaustion fails closed and never wraps. The final
counter value is not issued. Relaxed atomic issuance ordering does not affect terrain
or provide a cross-process/serialized identifier; contention cost is outside work
credits. No caller can construct a token from its printed number through this API.

`stage(token, &mut GenerationWorkCredits { samples, draws })` first checks the job
and current session capacity. It requires256 sample credits and the entire configured
maximum_draws_per_job credit allowance. Both are subtracted BEFORE generation and
are never refunded, including failed attempts. Successful `GenerationStageReport`
reports actual samples, draws and entries; quota charged is deliberately distinct
from actual draws. The generator entry cap is the minimum of per-job cap, remaining
staged aggregate cap and current session capacity. EntryLimit becomes EntryCapacity.
Other generation errors remain wrapped. Generation-attempt errors retain the pending
job; preflight errors preserve existing job state. WorkLimit and earlier errors
charge no credits. A successful stage retains its
complete private snapshot; a second stage returns AlreadyStaged. Empty snapshots
consume job slots and work credits but no staged entry credits.

There is no externally submitted result or out-of-order completion API. Private
staging requires exclusive mutable scheduler access; concurrent completion cannot
occur through this API. Unknown tokens fail lookup before work or state mutation.
No thread scheduling, time fairness or deterministic admission order is promised.

Staged entries do not reserve session admission capacity. Multiple staged snapshots
may fit current capacity independently yet compete on commit. `commit(token)` first
checks staged custody and accounting, then reserves/copies exactly one bounded entry
vector fallibly before calling consuming `WorldSession::create_snapshot`. Resident,
aggregate, structural and host absence checks are repeated there. Failure retains
the original stage and its token; success removes the job, refunds its staged entry
count and leaves a dirty revision-zero resident with no persisted generation. Commit
does not checkpoint. A successful commit makes the token stale: cancellation cannot
unload or otherwise remove the committed resident.

The transient commit copy adds at most one per-job entry vector beyond retained
staged snapshots. During editor construction there can be the original snapshot,
its copied vector and bounded editor BTreeMap entries simultaneously. This is not
an exact physical-memory ceiling: allocator overhead/over-reservation, session maps,
host read buffers and caller-owned input are outside the vector accounting. Commit
copy, host reads, vector scans/removals and session lifecycle work are outside
GenerationWorkCredits; each is logically bounded by the relevant job/session/host
limits, without a global CPU or repeated-call quota.

`cancel(token)` discards only one pending/staged job and returns
`GenerationCancellationReport { jobs, staged_entries }`. All stale, cancelled,
committed or foreign tokens return UnknownJob. `cancel_all_and_session()` invalidates
EVERY outstanding job and clears staged accounting BEFORE returning
`GenerationSessionAccess { cancellation, session: &mut WorldSession }`. The visible
report makes discarded work explicit. Callers may use normal editing, checkpoint,
load/unload and command queue operations through this access; no outstanding job can
survive arbitrary mutable session changes or replacement. `session()` exposes only
a shared reference. New admissions always recheck the current session.

`finish(self)` succeeds only with no jobs and a finishable session, returning HostStore.
Otherwise `GenerationFinishBlocked { scheduler }` preserves the entire owner inline,
including dirty residents, pending/staged jobs and the host writer lock. Narrow
result_large_err allowances on construction/finish avoid allocating another error
owner. Must-use annotations warn but cannot prevent caller drop or process loss;
the caller must recover blocked owners or explicitly cancel/discard. No automatic
cleanup saves pending jobs or dirty terrain.

Production source was originally authored for this branch. Simulation owns independent
fixture source and lead alone compiles; no tests, callbacks, filesystem fixtures,
threads, runtime or helper programs are executed by this team. No game code/data,
external implementation, crypto dependency or service is imported. M16 numeric
specification provenance and original terrain policy remain separate; prior exposure
and unresolved compatibility are recorded in the existing provenance documents.

Independent root/protocol production review found no required source correction.
World-team read-only review of eight simulation-owned fixture bodies found none:
constructor/finish custody, duplicate/capacity/stale/foreign tokens, precharged
failure budgets, staged aggregate release, failed host commit preservation, explicit
lifecycle invalidation and committed collision/edit/checkpoint custody are covered.
Protocol's stage-state wording correction was adopted: AlreadyStaged preserves the
existing staged state, while generation-attempt failures retain pending state.
This records source assertions, without execution or filesystem fixture evidence.
