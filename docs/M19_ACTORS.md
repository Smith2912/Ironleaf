# Bounded original actor custody

`Actors` privately owns fixed reserved slots containing authoritative BlockPos,
Inventory and revision. It adds no login identity, permissions, network binding,
actor persistence, world load or wall clock. The caller is trusted to select an
actor and expected revision; handles are custody selectors rather than proof of
authentication. Collision uses caller-selected opaque block states and original
point-cell movement, without game physics or registry compatibility claims.

`ActorLimits { maximum_actors, maximum_inventory_slots, maximum_stack_count }`
requires a positive stack-count limit. Zero actor/slot capacities are valid.
`Actors::new` reserves and initializes the full slot vector fallibly before issuing
a process-wide checked AtomicU64 owner ID. Owner IDs never wrap/reuse and exhaustion
fails closed. Issuance contention is outside movement/query budgets; IDs are not
portable across processes or persistence. No threads or runtime services are added.

`ActorAdmission` aliases owned `ActorState { position, inventory }`. `admit` checks
inventory slot length and its configured max_count against actor limits, then selects
the first vacant unexhausted slot. Existing Inventory invariants already enforce
actual stack counts. On failure `ActorAdmissionError { actor, error }` returns the
complete incoming state without mutation or inventory loss. Admission neither
checks position against loaded chunks nor assumes the actor is grounded. A new
actor begins at revision zero.

`ActorHandle` has private owner, slot and generation fields; only slot()/generation()
are inspectable. Every admission increases its slot generation with checked arithmetic.
Retirement clears custody immediately and returns ActorState exactly once. Subsequent
view/move/transfer/retire using that handle fails InvalidHandle; reuse has a distinct
generation. A slot whose generation reaches u64::MAX can be retired but never reused.
Foreign owner handles fail before mutation. No raw numeric handle constructor exists.
`view` exposes copied position/revision and a shared Inventory reference; there is
no mutable state escape. Retired state omits the former revision and can be readmitted
only as a new revision-zero actor.

`move_actor(session, handle, expected_revision, delta, limits, solid)` validates the
handle, exact current revision and checked next revision BEFORE invoking movement or
the collision callback. It reuses move_session_point over currently resident chunks
without I/O. Returned errors preserve position, inventory and revision; callback side
effects remain external and cannot be rolled back. Every successful movement increments
revision, including blocked axes, zero delta and unchanged position. The returned
`ActorMotionReport { revision, motion }` reports both ownership revision and movement.
Movement/query caps are per operation, not deadlines or cumulative resource quotas.

`transfer_actor(handle, expected_revision, source, destination, count)` uses the same
revision preflight before Inventory::transfer. That existing transfer validates both
resulting slots before committing, conserves the opaque item's count and fails without
slot changes. Actor position/revision also remain unchanged on errors. Success returns
`ActorTransferReport { revision, transfer }` and advances revision exactly once.
No item acquisition, permission, metadata, crafting, cross-actor trade or vanilla
stack limits are inferred. Revision overflow fails closed for both operations.

Resident inventory slot storage is logically bounded by maximum_actors times the
per-inventory slot cap. Incoming inventories were caller allocated; allocator
over-reservation, overhead, arbitrary callback work and repeated operations are
outside these limits. Actor admission/move/transfer add no inventory copies. Explicit
retirement lets callers recover inventory, but must-use annotations cannot prevent
drop/process loss. There is no automatic save or shutdown durability claim.

Production was originally authored for this branch. Lead owns module wiring,
independent fixture source and compile-only validation; protocol reviews source.
No callbacks, tests, filesystem fixtures, compiler, runtime, helper, game implementation
or extracted data were executed/imported by this team. Authentication remains
failclosed and separate. New authored work is GPL-3.0-only; prior exposure and release
compatibility gaps remain documented in the existing provenance records.

World/protocol read-only review of six independent lead fixture bodies found no
required correction. Fixtures cover returned admission inventory, zero/full limits,
retirement/reuse/foreign handles, count conservation and stale revisions, unloaded
movement and generated terrain collision with shared actor revisions and unchanged
world tokens. Overflow/exhaustion guards are source reviewed, not forced by fixtures.
The move_actor-only too_many_arguments allowance preserves explicit session,
handle/revision and caller collision policy parameters; no broad lint exemption.
