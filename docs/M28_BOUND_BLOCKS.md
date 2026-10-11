# Original host-bound resident block requests

`BoundBlockIntentQueue` connects current host-issued bindings to M27's owning
resident edit/neighbor path. It stores `BoundBlockIntent { token,
expected_actor_revision, command }` in a bounded reserved FIFO. Admission proves
no current grant, identity or permission. `Bindings` remains a trusted host
association, and LoginGate remains blocked. This adds no network/game packet,
inventory cost, breaking/loot rule, line of sight or vanilla reach semantics.

`BoundBlockLimits` independently caps queue size and whole dispatch size, including
zero. Push failure preserves the FIFO and the caller's Copy intent. `pending`,
`len`, `is_empty`, `step` and `limits` expose readonly custody. `cancel_all`
discards pending requests only, never accepted edits or notices. Dropping a queue
can discard pending intent; explicit caller handling is still required.

## Admission and outcomes

`advance` borrows Actors/Bindings immutably and ResidentInteractions mutably.
It checks the whole pending count, checked dispatch-step successor and available
`BoundBlockCredits { operations, actor_queries }`. It fallibly reserves bounded
all-command, admitted-command, original-index and outcome arrays before effects.
M27's pure preflight checks worst-case seven notices for every pending request and
all center/neighbor coordinates, including requests that later fail authority.
This is conservative original policy; even a revoked boundary request can reject
the whole batch before grant inspection.

Each admission resolves its stored token against the supplied current registry
and live actor owner, checks expected actor revision, queries that actor's current
resident cell, then checks original host-selected Chebyshev reach. Complete i32
coordinate differences and their absolute values fit i64. `BlockReachPolicy`
selects a u32 cell distance; no game reach value or geometric ray is inferred.
The actor cell query never loads or saves. Target validity is evaluated by the
normal resident CAS, and an unloaded target can be an individual session failure.

Authorized commands retain FIFO order and enter exactly one M27 advance. Binding,
actor/revision, actor-residency and reach failures produce individual authority
outcomes without edits/notices. CAS conflicts and session errors remain separate
attempt results. `BoundBlockResult` reports original pending index, token,
dispatch step, common final world step and result. The nested BlockEvent retains
its editor-local tick and single-command index zero; BoundBlockResult.index is
the original pending request index. Neighbor causes record world changes, not
authenticated actor provenance.

A whole error preserves pending requests, queue step, world state, notices and
caller credits. Readonly authority queries may have occurred before a later
M27 allocation/session rejection; accepted-work credits do not measure those
rejected-call queries or allocator work. Accepted dispatch consumes all pending
requests, charging one operation and one conservative actor-query credit each,
including failed authority. No refund is given. Empty/all-invalid dispatch
advances the queue step without calling a zero-command world step. Outcomes and
mapping are preallocated, and no fallible work follows accepted world effects.
The internal Invariant placeholder is replaced under M27's exact result-count
contract; it is not a claim that an outer failure can undo visible writes.

## Authority and dirty ownership

No callback, actor mutation, grant mutation, load or I/O is introduced during
dispatch. Immutable Actors/Bindings borrows keep admission facts current through
one synchronous filtered world step. Revocation/disconnect/regrant before the
next call invalidates old queued tokens; this supplies no concurrent interruption
of an accepted batch. The host must select the correct actor/binding/world owners.

Block CAS does not advance actor revision or consume inventory. Changed edits
advance the existing editor revision/dirty state and publish M27 notices; conflicts,
no-ops and errors do neither. All dirty state remains in the interaction owner's
WorldSession. Readonly support drain still returns proposals only. To apply one,
the host must explicitly enqueue it with a current binding and actor revision;
revocation can reject that request, and intervening target edits cause normal CAS
conflict. Adding actor movement/inventory effects later requires a new serial
authority/effects contract, rather than reusing this immutable-admission proof.

Per-call command/credit bounds and pending-notice capacity bound fanout and
inspection. Explicit repeated host advances/proposals can cycle, and physical
heap limits, global termination, deadlines and runtime correctness are unproved.
Underlying editor allocations and existing custody caveats remain. M25 loading
blocks and M26 Unsupported durability/recovery capability are unchanged.

## Provenance and evidence

The queue, reach/admission policy and filtered index mapping are independently
authored over existing original Actors/Bindings/M27 interfaces. No external
implementation, game data, source, dependency or authentication evidence was
imported. Eight independently authored source fixtures cover revoke/regrant/foreign
registry, actor reuse/stale revision, serial CAS, whole-work/fanout/boundary/session
rejection, unavailable actors/negative routing/signed reach, revoked support
proposals, capacity/cancellation/empty dispatch and mixed authority index holes.
Four-team review and parent compile-only evidence are recorded separately. No
fixture/helper/callback/filesystem scenario or gameplay runtime was executed.
