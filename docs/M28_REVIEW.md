# M28 host-bound block intent review

Production and eight independent fixture bodies were initially staged outside Git
and Cargo discovery under task/m28-draft until separate M27 publication. The lead
then promoted them to integration/src/bound_block_intents.rs and
integration/tests/bound_block_intents.rs; the formatted production and final mixed
fixture were reread without correction. This document is source-review evidence,
not a publication or runtime acceptance claim.

Final M28_BOUND_BLOCKS contract review identified a doc-only distinction: nested
BlockEvent.command_index is editor-local zero under the single-command editor
path; the original pending index is BoundBlockResult.index. The compacted session
index is discarded during merge. The lead's corrected contract sentence was reread
and resolves that finding; no correction remains. Production mapping requires no
correction. No compiler, test/helper, filesystem scenario, callback, runtime,
network or research was executed
by this reviewer. Existing status/authentication paths are untouched.

## Source bounds and effects

Pending capacity is fully fallibly reserved at construction. Enqueue retains a
private BindingToken plus expected actor revision and requested BlockCommand; it
does not resolve or grant authority. Dispatch checks selected count, checked step
successor, independent operation/actor-query allowances and actual bounded vector
reservations before queries or effects. All selected commands undergo M27's exact
pure fanout/coordinate preflight, including commands that later fail authority.

Every selected token is resolved against the supplied current Bindings and Actors
before admission. Live actor revision, resident actor cell and original Chebyshev
reach are checked without world mutation, loading or saving. Full signed-i32
differences and absolute values fit i64; no floating point or game reach value is
inferred. Immutable actor/registry borrows plus no callbacks preserve admission
through one filtered block step; no block command mutates actor inventory/revision.
The host still supplies the correct owner/world association and establishes its
own authentication/permissions outside this pure policy.

Authorized commands retain FIFO order and map back to original requested indices.
Exactly one M27 advance executes a nonempty filtered batch. Its complete preflight
still applies; whole rejection preserves queue, dispatch step, world/notices and
credits. Bounded readonly authorization queries can already have occurred, so
unchanged credits do not imply zero attempted work or a CPU-time guarantee.
Accepted dispatch consumes every selected request and conservative allowance,
including individual authority/CAS errors. Serial changed CAS emits M27 notices;
conflicts and failed authority do not. Actual effect/result merge requires no new
allocation. The internal Invariant placeholder is overwritten under M27's exact
result-count contract, not a new rollback or public trusted-event seam.

Empty/all-invalid dispatch advances queue step without advancing world step. Result
world_step records the final existing or accepted world step, including failed
authority outcomes. Cancellation removes pending requests only; accepted changes,
notices and dirty checkpoint state remain. No mutable Actors/Bindings escape or
concurrent revocation claim exists: host revocation precedes the synchronous call.

## Eight prospective source bodies

Fixtures cover revoked/regranted and foreign registries, retired/reused actors and
stale revision, serial CAS conflict/changes without actor revision, whole work/
fanout/boundary/lower-session-cap errors with retained custody, unavailable actor
residency and negative routing, exact signed reach at 4294967294 versus one less,
queued support proposal revoked before dispatch, zero/full/per-dispatch capacities,
empty dispatch and cancellation, and mixed revoked/live original-index mapping.
The mixed batch yields successful outer results at indices zero/two, revoked failure at one,
one world step and fourteen actual notices, while charging three selected requests.
No fixture is a captured game/OS result. Fixture directories use bounded exclusive
creation and cleanup restricted to the owned direct child of canonical temp root.

## Remaining scope

This is original host authority policy, not network authentication, player identity,
vanilla reach/break/place rules, inventory cost/loot, line-of-sight/shape/physics or
registry parity. Logical vector/work caps prove no strict physical heap quota,
allocation fault behavior, CPU/OS deadline or runtime acceptance. Existing owner
drop/process-loss and directory/recovery caveats remain. No game implementation,
data, dependency or external evidence was imported. LoginGate remains blocked and
M23 remains status-only. Future actor/grant-mutating commands require a new serial
authorization contract rather than silently reusing this immutable-admission proof.
