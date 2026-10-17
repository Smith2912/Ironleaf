# M48 world-team output scheduler review

Read the entire final `crates/ironleaf-java/src/delivery_scheduler.rs`, all eight
prospective bodies and complete script helpers initially in
`../m48-draft/scheduler_tests.rs`, then promoted to
`crates/ironleaf-java/tests/delivery_scheduler.rs`,
and `M48_DELIVERY_SCHEDULER.md`. No remaining correction was found after the
full-cycle fairness repair below. No compiler, helper, assertion, callback,
transport, filesystem scenario or runtime was executed by this reviewer.

The scheduler borrows exclusively paired delivery owners and transports for the
call, stores only a cursor and performs no allocation or reads. Slot count,
independent five budget caps and output-event capacity are validated before
effects; zero-work calls preserve owners, events, cursor and callbacks. Each
slot is visited once at most. Local pools reset between owners only; aggregate
operation and byte pools stay shared for the entire sweep. Every attempted write,
including Pending and failure, spends an operation before the callback. Offered
bytes are bounded by the immutable current front and both remaining byte pools.

Only a valid positive in-range write count debits bytes and acknowledges that
captured private front token. Partial acknowledgement leaves the M47 capacity
charge intact, and a completed frame is removed only once. Pending ends the
visit immediately, preventing same-sweep busy retries. Empty/terminal owners
invoke no callback. Transport faults, zero/oversized counts and impossible
acknowledgement inconsistency abort only that owner and report its exact cleanup
custody, preserving earlier acknowledged effects and other owners' progress.
Callbacks remain trusted external work and must be nonblocking; this source
supplies no deadline or peer-delivery proof.

Initial review identified aggregate exhaustion on the final slot of a full cycle
returning to the original start. With two busy owners, local sixteen/global
seventeen operations could repeatedly favor the same owner sixteen-to-one. The
final source rotates a completed cycle by one even if its last slot exhausts
credit; partial exhaustion still resumes at the next unvisited slot. The existing
fairness body now uses two 64-byte frames and one-byte reports: the first sweep
spends sixteen/one, the second reverses order, and both offsets become seventeen.
The entire final production and all eight bodies/helpers were reread after this
repair. This is bounded scheduling opportunity, not elapsed-time or identical
transport-throughput fairness.

Remaining source assertions cover all admission/zero cases, 65-slot refusal,
shared three-byte clamping, scarce one-operation resumption, full-cycle rotation,
multi-frame partial offers without duplicated bytes, Pending suffix resumption,
three failure forms after an earlier byte acknowledgement and another slot's
progress, and empty/closed visits. Events beyond actual progress are untouched.
Counters cannot exceed the fixed remaining pools; constant event/report ceilings
bound those inline representations, not total allocator or stack use.

The caller must preserve slot order; changing pairing/order changes scheduling
identity, with no remembered connection authority or actor association. No phase,
world freshness, authentication, registry meaning, actual socket or executable
play bootstrap is established. Parent alone promotes and performs compile-only
checks; fixtures remain prospective source evidence.

Parent compile-only linting identified needless range indexing of the event
slice. The final loop uses `events.iter_mut().take(visits).enumerate()` and assigns
the current event through its borrowed cell. The prior capacity preflight ensures
exactly the same bounded visit sequence; early return still leaves the remaining
event cells untouched, and cursor/fairness calculations use the unchanged visit
index. This reviewer reread the entire final formatted production and all eight
promoted fixture bodies/helpers after that repair, without correction. No API,
budget, acknowledgement, callback or fixture assertion behavior changed. Source
review did not substitute for compiler/lint validation, and no checks were run
by this reviewer.
