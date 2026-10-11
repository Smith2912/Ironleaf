# M38 mixed actor intent world review

This worker independently read the promoted
`crates/ironleaf-integration/src/body_actor_intents.rs` and
`crates/ironleaf-integration/src/body_actor_frame.rs`, their contract
`docs/M38_BODY_ACTOR_INTENTS.md`, and the existing actor and inventory transfer
implementations. This worker also read the entire helpers and all eight frozen
fixture bodies promoted unchanged to
`crates/ironleaf-integration/tests/body_actor_intents.rs`. No required correction was found. This document
records source review only. No compiler, helper, assertion, callback, filesystem
scenario or runtime was executed.

The private queue retains host-supplied binding tokens, exact expected revisions
and original intents. Constructor checks both 256-request hard caps and all five
finite configured batch accounts before reserving pending storage. Dispatch
checks count, successor step, all incoming accounts and request credits, then
fallibly reserves the actual result count before its first debit or live effect.
An outer refusal preserves queue, actors, world, step and work accounts.

Accepted requests share one remaining ledger throughout the FIFO loop. Move
reuses the M37 collision attempt with fresh proposal and apply; transfer charges
one logical authority query before current binding resolution, then invokes the
original actor transfer without charging geometry pools. Neither branch refills
work or rebases an expected actor revision. Each result retains its original
index and intent, post-attempt global actor revision and world step. Earlier
accepted effects remain after later per-request refusals. Failed motion actions
retain their nested private proposal inline for explicit caller retry.

Actor transfer checks the live handle, exact revision and both revision
successors before invoking inventory transfer. Inventory transfer validates both
indices, distinct slots, nonzero count, source availability, count subtraction,
item agreement, destination addition and maximum count before either assignment.
Both indices remain valid under the exclusive borrow and unchanged slot length.
After the first assignment, only the second prevalidated assignment, fixed
revision/dirty metadata and fixed report construction remain: no allocation,
callback or returned error. It changes no position or world state.

Pending cancellation returns a bounded drain and retains reserved capacity;
dropping its remainder discards pending intent without undoing accepted effects.
Result allocation precedes all effects, and inline error custody avoids a new
allocation after an earlier successful row. Compile-time width assertions bound
the authored row/error values and 256-row payloads, rather than physical heap,
stack, allocator overhead or elapsed execution time.

The existing ActorIntent representation is an original fixed 13-byte payload.
The frame adapter validates the bounded outer frame, envelope ID2 and exact
payload before queue admission. It preserves host-only token/revision binding
and acknowledges first-frame consumption only after successful queue admission.
Incomplete input returns no acknowledgement; malformed payload, unknown envelope
or full queue leaves pending intent unchanged. Coalesced trailing bytes remain
with the caller, and acknowledgement establishes neither authority nor action
commit. No
Minecraft packet, identity, permission, inventory rule or physics equivalence is
claimed. Catalog/geometry semantics remain the original M35/M36 policies; no
external game implementation, data or runtime oracle was read/imported.

The eight fixture bodies cover move/transfer/move exact successors with one shared
ledger; a committed transfer surviving a stale move and later actor collision;
invalid zero-count transfer preserving inventory/revision for a later move;
authority, world-cell and actor-slot action refusal retaining the private motion
proposal for explicit retry; whole admission refusal, revoke, cancellation and
empty dispatch; every incomplete frame prefix and malformed/unknown/trailing
payload; coalesced first-frame acknowledgement with independently supplied host
fields and full-queue refusal; and frame-admitted real move/transfer dispatch.

The successful mixed fixture consumes seven authority queries (three, one,
three), sixteen logical world cells, eight world-box pairs, eight actor slots
and four actor-box pairs. Its final actor revision is three and inventory is
one item in each slot; world step remains one. The later stationary-actor hit
has exact entry infimum 1/2: the inner moving box initially has a half-cell gap
to the adjacent inner box and translates one cell. These are source-derived
expectations, not measured runtime results. Failed action retries reuse the
preserved proposal explicitly and allocate no result storage after an earlier
commit. Original bounded owned-root acquisition/cleanup helpers remain fixture
source only; no filesystem action was performed by this review.
