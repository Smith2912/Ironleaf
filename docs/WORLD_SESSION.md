# Original bounded world session

WorldSession privately owns one HostStore, a sorted vector of zero to two residents,
cached per-resident non-default entry counts, an aggregate count and a global step.
Each resident owns its ChunkEditor. SessionLimits independently caps resident chunks
(hard maximum two), entries per chunk, aggregate entries and commands per step.
Zero limits are valid. new rejects a chunk cap above two before fallibly reserving
the configured bounded resident capacity. No mutable editor/store reference escapes.
new takes HostStore by value; failed construction drops that consumed store using
its existing best-effort lock cleanup. It returns no recoverable store owner on error.
The readonly resident, resident_count, total_entries, step and block accessors do
not perform disk I/O. Unloaded block access returns WorldError::Unavailable.

## Residency and edits

load and create_empty reject AlreadyResident, then ResidentCapacity, before host
I/O. load requires a fully validated existing host record; absence is MissingChunk.
Its entry count is checked with checked aggregate addition before editor construction
and insertion. Editor restore independently enforces the per-chunk bound. Failed
loads leave all resident/accounting state unchanged. create_empty first validates
host absence, rejecting ExistingChunk or forwarding corrupt/I/O failures, then
constructs a dirty empty editor at revision zero and no disk generation. There is
no implicit creation, loading, replacement, world generation or dimension inference.
Both operations maintain signed (chunk x, chunk z) order, independent of load order.

apply_step rejects whole-batch command count, step overflow and fallible outcome
reservation before any edit or step change. Each accepted batch increments the
global step once, including empty batches. Its SessionCommandResult values carry
that step, original zero-based command_index and an independent result. Commands
execute serially and continue after errors; this is not a whole-step transaction.
chunk_position uses the existing Euclidean 16-cell partition for every signed
coordinate. An unloaded target is NotLoaded and causes no host I/O.

Before an edit, cached prospective counts are computed without snapshot cloning.
Growth is possible only when actual equals expected and changes from that chunk's
configured default to a non-default state. The aggregate cap rejects such growth
before editor apply. Conflict/no-op and non-default replacement need no extra entry.
A successful non-default-to-default change frees one entry; a later command in the
same batch can use it. Only changed Applied events update cached counts. Per-chunk
capacity failures remain the editor's BlockEvent WorldFailure, and conflicts remain
BlockEvent conflicts. Aggregate/NotLoaded rejection occurs before local editor apply
and advances no editor tick. For applied editor commands the existing BlockEvent tick
is the resident editor's local logical sequence, distinct from the world step and
SessionCommandResult command_index. No tick or state is claimed to match game time.

Cached count underflow or an impossible resident read failure returns Invariant
before editing/removing. Private mutation paths maintain the counts; readonly
access cannot bypass them. Bounds are logical entry counts, not allocator byte
guarantees. Existing sparse maps/snapshot allocation retain their documented
infallible allocator behavior, and repeated calls are not a global CPU quota.

## Persistence, unloading and ownership

prepare_checkpoint(position) rejects NotLoaded and captures the editor's bounded
snapshot. checkpoint(position, token) rejects unloaded positions and invokes the
existing coordinator, whose validation rejects mismatched/stale tokens before I/O.
Existing Host/Checkpoint error distinctions, visible generation advancement,
DirectoryUnconfirmed dirty status and unknown rename outcomes remain unchanged.
See HOST_PERSISTENCE.md and HOST_LIFECYCLE.md for trusted-local-root and durability
limitations. A freshly loaded editor is clean because it has no pending edits;
that is not retroactive directory-sync evidence.

checkpoint_all reserves the full bounded result vector before host writes, then
prepares and commits each resident independently in sorted coordinate order.
ChunkCheckpointResult carries position and Result<CommitReport, SessionError>;
preparation/commit failures are recorded and processing continues. Earlier visible
commits are retained on a later failure: there is no whole-world atomic commit,
rollback, retry or hidden repair. Empty sessions return an empty result vector.

unload(position, RequireClean) rejects dirty residents unchanged. DiscardDirty is
an explicit in-memory discard, reporting discarded_dirty; it never checkpoints or
deletes the host target. On accepted unload cached count subtraction is checked
before removal. finish consumes the session and returns the still-lock-owning
HostStore only if all residents are clean or absent; clean resident editors are
dropped without I/O. Any dirty resident returns SessionFinishBlocked { pub session },
preserving all residents, counters and the host lock. finish alone has a scoped
clippy::result_large_err allowance to return that whole owner inline without a new
allocation during blocked shutdown. Must-use annotations encourage handling but
do not preserve data after dropping the blocked result, process termination or
allocator failure. There is no automatic save, cleanup, reload or finish barrier.

RecordLimits independently bounds stored-record bytes/entries. A smaller host cap
may reject a resident checkpoint without removing its pending edits. This session
introduces no aggregate disk quota, background eviction, worker concurrency or
cross-dimension keying. It remains one explicit dimension context.

## Evidence and provenance

World team authored session.rs and this contract from the owner's M9 requirements;
lead owns module/getter interfaces and compile checks, simulation owns independent
session test fixtures, and protocol performs source review. This team performed
no compile, tests, runtime, filesystem fixture execution, installations or imports.
Source review/compilation cannot establish filesystem/crash or gameplay behavior.
New source/docs are original GPL-3.0-only; prior exposure is recorded in PROVENANCE.md
and no legal clean-room claim is made.

World-team read-only review of seven independent session fixture bodies found no
required correction. Authored coverage includes negative chunk boundaries, global
step/local tick separation, aggregate deletion/reuse, per-chunk failure events,
whole-step count and empty batches, pre-I/O residency guards, failed load staging,
dirty owner/lock recovery, sorted partial checkpoint visibility and zero/hard chunk
limits. This is source consistency evidence; fixtures were not executed by this team.
