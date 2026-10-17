# M31 original staged world transaction

This is an independently authored in-memory preparation/commit contract. It adds
no Minecraft item rules, reach rules, registry IDs, physics parity, authentication,
filesystem operation or durable multi-record transaction.

`ResidentInteractions::prepare_changed(command, maximum_staged_entries)` returns
an exclusive `PreparedInteraction` only for an exact expected-state match and a
changed replacement. `event()` and `step()` inspect the staged event and proposed
world step. `commit(self)` returns one `SessionCommandResult` with index zero and
an `Ok` changed event. Dropping the guard discards the private candidate and leaves
the live editor, world step, accounting and notice queue unchanged.

Preparation first checks the ordinary one-command interaction limit, conservative
seven-notice fanout, all center/axis-neighbor coordinates and actual reserved FIFO
capacity. It then checks the session command allowance, step successor, resident
metadata, expected state, non-no-op replacement and prospective per-chunk and
aggregate entry counts. Existing notices remain ordered. The ordinary `advance`
API and its conflict/no-op behavior remain unchanged; this new guard rejects
conflicts and no-ops without advancing the live tick or step.

`MAXIMUM_STAGED_WORLD_ENTRIES` is 4096. The supplied staging limit may be zero, but
must not exceed that hard cap. Both the actual resident entry count and its
prospective count must fit. The editor's original configured entry capacity is
preserved even when it exceeds 4096. A smaller staging allowance does not change
the persistent resident policy. `StagedEditError` distinguishes invalid limits,
capacity, conflict, no-change, snapshot, editor/world and invariant errors through
`SessionError::Staging` and `InteractionError::Session`.

`ChunkStore::try_snapshot_chunk` checks actual count before `Vec::try_reserve_exact`
and copies entries in deterministic local-position order. The editor rebuilds a
complete private candidate, preserving its default, configured limit, persisted
generation, revision, dirty state and logical tick, then performs exactly one
changed CAS on that candidate. Tick/revision overflow and every returned staging
error precede any live mutation. The successful candidate advances tick and edit
revision once and becomes dirty. The session verifies staged physical counts
against cached metadata before handing out its private guard.

The private session guard holds direct mutable references to the exact resident,
step and aggregate count; the public interaction guard additionally holds the
notice FIFO. These exclusive borrows prevent replacement, unloading, competing
edits or index changes while prepared. The notice cause is fully validated before
the guard is returned. Commit installs the candidate and precomputed counters,
then appends seven notices in center, -X, +X, -Y, +Y, -Z, +Z order. There is no
query, callback, fallible operation, index lookup, assertion or allocation after
the first live installation. All seven FIFO slots were reserved and checked
before preparation completed. Old editor storage is released during replacement;
deallocation is outside the logical allocation-reservation accounting.

The snapshot `Vec` reservation is fallible. Stable `BTreeMap` provides no fallible
reservation, so rebuilding the private candidate and its private CAS may abort on
allocator exhaustion before either live actor/world effect. The candidate, bounded
snapshot and ordinary simulation event staging coexist temporarily. Logical entry
counts are bounded; allocator overreservation and the old/live editor storage are
not a strict physical-memory quota. Entry copying/rebuilding is bounded by the
staging count, not a wall-clock deadline or preemption guarantee.

This API does not charge work credits itself. The joint item-placement caller
reserves its policy's maximum world staging entries and actual inventory slot
count before either private copy, with no refund for accepted preparation errors.
Actor debit and world preparation must both finish before either infallible
commit; callers must perform no fallible work or callbacks between those commits.
This preserves returned-error atomicity in that exclusive in-memory operation.
Process termination, panic/allocator abort, durable checkpointing and crash-safe
cross-record recovery remain separate concerns. No guard authorizes persistence
or automatically applies support proposals.

Two new private editor fixture bodies cover tick/revision exhaustion, prospective
growth/staging caps, preserved larger configured capacity and dropped candidates.
They are source only, intended for parent compile/link checks without execution.
The worker ran no compiler, fixture, callback, binary or filesystem scenario.
