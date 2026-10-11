# Independent actor intent source review

World team read the independently authored actor_intents production source without
executing callbacks, tests, helper programs or compilation. The reviewed contract is
an original internal operation payload and trusted-caller dispatch, not a game packet
schema or authenticated gameplay path. Login/authentication remains failclosed.

The exact thirteen-byte parser selects Move or Transfer and reads three big-endian
32-bit fields. Signed motion coordinates preserve their signed values; transfer
fields preserve unsigned bit patterns including values above i32::MAX. Unknown kinds,
truncation and trailing payload return errors. Parsing allocates no owned actor state
and obtains no handle, expected revision, player identity or permission from bytes.
Queue binding uses explicit caller-supplied private ActorHandle and expected revision.
Possessing a handle or structurally valid intent is not authorization evidence.

Queue admission preserves pending FIFO on capacity/allocation failure. Whole-dispatch
preflight checks batch cap, checked queue step, checked sum of the configured maximum
query budget for every Move, operation/query credits and fallible result reservation.
Only after all pass are credits charged and the queue step advanced. Preflight
failure leaves actors, credits, step and pending commands unchanged. Conservative
query credits are charged even when handle/revision validation fails before movement.
Transfers charge an operation but no motion queries. These quotas are logical bounds,
not wall-time deadlines or proof of actual query count.

Accepted commands attempt FIFO operations with independent result indices. M19 owns
handle and exact revision validation before movement callbacks or inventory mutation;
stale and foreign handles cannot modify another actor. Failures preserve that actor
but consume accepted intent and conservative credits. Earlier successful results are
not rolled back. Successful operations advance actor revisions, distinct from the
queue step; an accepted empty dispatch advances the queue step. Session remains a
shared reference and its block edits, step, snapshots and persistence are untouched.

The original fixed solid_state policy classifies one caller-selected opaque state as
solid. No vanilla physics, item registry, action permissions, identity mapping or
network authentication semantics are established. The queue accepts commands before
it knows whether actor handles, inventories or loaded chunk positions will satisfy
dispatch. Parser/custody/work bounds and bounded result allocation do not provide a
global repeated-call CPU quota, physical allocator ceiling or automatic shutdown save.

Production source review found no required correction. Read-only review of nine
independent connected fixture bodies also found none. Literal signed/unsigned fields,
every truncation/trailing/unknown kind, generated collision followed by transfer,
revision ordering and consumed individual errors, whole-work/batch/query-overflow
rejection, queue capacity/cancellation/empty steps, stale/foreign handles, unloaded
movement and no-refund query/distance failures match the reviewed implementation.
World tokens/steps and conserved item totals remain distinct from actor revisions.
Private step/revision exhaustion and allocator failure are source guarded rather than
fixture forced. This document makes no execution or live compatibility claim.
New authored material is GPL-3.0-only and remains subject
to the branch's accurately recorded prior exposure and provenance limitations.

Final followup reviewed enqueue_internal_actor_intent_frame and two independent
frame fixture bodies with no correction. The original ID2 envelope decodes one
complete frame, validates the exact intent payload, admits the explicit trusted
host binding, then acknowledges consumed bytes. Incomplete, unknown, empty/trailing
payload and full queue cases leave queued intent unchanged without acknowledgment.
The literal fifteen-byte frame contains no actor or revision fields; two identical
coalesced frames are bound to different host-selected actors without changing either
actor during enqueue. Reviewed M20 fixture source totals eleven bodies. No callback,
test, compiler, network or runtime execution occurred during this review.
