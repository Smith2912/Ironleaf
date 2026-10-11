# M18 scheduler ownership and budget review

## Scope

Independent review covers the original generation scheduler's contract, production
and authored fixture source. Original terrain and fail-closed authentication remain
separate. No test, compiler, filesystem scenario, provider/callback/HTTP/runtime,
installation or external source/schema research is performed by this worker.

## Review requirements

Admission, job/staging capacity and fallible allocation must precede published
ownership. Tokens must identify their originating scheduler and reject stale or
duplicate results under explicit association rules. Arithmetic and token-generation
overflow must fail closed. Session lifecycle mutation must invalidate an admission
assumption wherever commit depends on it; validation cannot silently replace an
existing resident or disk record.

Cancellation must distinguish uncommitted staged work from an already published
resident. Before commit, it can discard only scheduler-owned staging. After commit,
it cannot pretend to undo session ownership, file effects or dirty edits. Completed,
cancelled and rejected outcomes need explicit custody/reporting and no silent
duplicate commit. Blocked finish must return the whole scheduler/owner; caller
drop/process termination still defeat in-memory retention.

Budgets must accurately state whether a job attempt is atomic or resumable and
what samples, random draws, entries, host checks and allocations it bounds.
Logical counts do not imply physical heap quotas, wall-time fairness or runtime
proof. Failed attempts/retries and work spent before rejection must be reported or
explicitly outside budget scope. Bounded scheduling cannot invent release terrain,
authentication or compatibility evidence.

## Source and fixture review

Read-only review covered frozen `generation_jobs.rs`, lead `session_queue.rs`,
module exports, the internal-frame enqueue helper and five lead queue fixture bodies, plus
[M18_SESSION_QUEUE.md](M18_SESSION_QUEUE.md). No source blocker or required queue
fixture correction was found. Scheduler contract
[M18_GENERATION_JOBS.md](M18_GENERATION_JOBS.md) and all nine independent bodies
in `tests/generation_jobs.rs` were also read. One contract wording issue was
corrected by its owner: generation-attempt errors retain Pending, while preflight
errors preserve the existing state, including Staged on AlreadyStaged. No pending
required correction remains. Compile validation is separately lead-owned; no
executed assertion is implied.

Scheduler construction validates positive job count and draw allowance>=256,
reserves fixed job storage fallibly and returns the consumed WorldSession inline
on rejection/allocation failure. Finish returns the whole scheduler if jobs remain
or its WorldSession rejects dirty finish. Scoped large-error allowances preserve
inline custody rather than adding a fallible shutdown allocation. Dropping either
returned blocked owner or terminating a process can still discard memory/locks.

Admission checks duplicate coordinate, job count and read-only session capacity
before issuing a private token. Process-local global AtomicU64 issuance uses
checked addition; counter MAX fails rather than wrapping/reusing IDs. Tokens from
another scheduler or a removed job cannot match a live local job. Token possession
is not a cryptographic capability, and persistence/cross-process identity is not
provided. Issuance contention/retry cost is outside generation work credits.

Stage validates a pending token/current capacity before charging exactly256 sample
credits and configured maximum-draw credits, then attempts full synchronous
generation with per-job/current-session/remaining-staged entry clipping. Even a
failed generation attempt keeps these charges; preflight rejection before an
attempt keeps credits. The pending job remains on failure. Success reports actual
samples/draws/entries separately and counts only published staged entries. These
are conservative admission credits, not resumable columns or measured CPU/heap
work; no automatic tick/time scheduling or refund is supplied.

Commit preflights staged-count subtraction and fallibly copies one bounded entry
vector before the consuming create_snapshot call. Returned failures preserve the
original stage and job token. Successful validation/host absence admits dirty
resident custody before infallible job removal/accounting; no duplicate commit
or later cancellation can reverse it. The copy, editor/BTreeMap construction,
bounded host read and allocator overhead are additional work/transient memory,
outside sample/draw credits. Per-job/staged/resident logical limits are separate
and capacity inspection is not a durable admission reservation.

Only read-only session access is exposed while jobs live. cancel_all_and_session
clears all jobs/staged accounting before returning mutable session access and a
visible cancellation report. Thus edits/unload/checkpoints/replacement cannot
leave a staged token usable after changed lifecycle assumptions. Cancellation
before commit discards scheduler-owned intent/staging; after commit its token is
stale and the dirty resident persists. The caller can still drop/replace owners
through ordinary Rust mechanisms; the API does not guarantee preservation then.

The command queue fallibly reserves its full configured bound, rejects push before
mutation and retains the entire FIFO on apply_step whole rejection. Accepted steps
consume all commands, including conflicts/unloaded/per-command failures; earlier
effects remain. Explicit cancel_all discards pending intent only. Zero-capacity
empty accepted advance still increments session step. Scheduler cancellation
before mutable access remains committed even if a later queue advance rejects;
these are separate operations, not one transaction. Five fixtures cover whole-step
rejection/token preservation, ordered edits/conflict, unloaded/empty steps and
generation commit->job cancellation->queued edit, plus incomplete/malformed/full
queue input custody. The enqueue helper reuses complete bounded original frame
decoding, pushes only a validated command and acknowledges consumed bytes only
after successful queue admission. Incomplete, malformed or full-queue input
does not change pending intent. Its literal 22-byte fixture is an original
internal envelope, not a Minecraft packet. No fixture was executed.

Nine scheduler bodies cover constructor failure returning a dirty session,
pending blocked finish custody, duplicate/capacity/stale/foreign tokens, unchanged
credits on preflight rejection versus conservative charges on invalid generation,
staged aggregate release/empty generation, corrupt host commit retaining staging,
all-token invalidation before resident mutation, committed collision/edit/CAS and
checkpoint/dirty-finish/reload behavior. The additional competing-stages body
admits and stages two individually fitting jobs, commits one, then verifies that
aggregate rejection retains the other stage and the first dirty resident/token.
Further assertions distinguish a 512-draw admission charge from 256 actual draws
and show staged-only terrain remains unavailable to movement. Dynamic entry counts exercise capacity
relationships using the original generator; they are not an independent terrain
oracle. Token-counter exhaustion and allocator failure are source-reviewed only,
not forced by these fixtures. The fourteen total scheduler/queue bodies contain
owned filesystem scenarios but were never executed. No runtime fairness, crash
durability, authentication or vanilla acceptance claim follows.

## Development evidence boundary

[DEVELOPMENT_BLOCKERS.md](DEVELOPMENT_BLOCKERS.md) separates owner-supplied runtime,
lawful game-data and concrete external-action inputs from developer evidence/work.
Current original bounded scheduling needs no generic approval. Exact modern auth
service/key/identity/switch contracts, configuration/play field/prerequisite order
and lawful registry/worldgen release rules remain finite research/implementation
gates; source fixtures or a caller Verified flag do not resolve them. A future
runtime request should name an executable vertical scenario and supported boundary,
not a blanket parity claim. Current library work launches no Minecraft server.
