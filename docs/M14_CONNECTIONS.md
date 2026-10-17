# Original bounded connection ownership manager

ConnectionManager<T: CandidateTransport> privately owns fixed slots. Each admitted
slot owns exactly one TransportDriver and transport T. ConnectionHandle contains
slot index and generation; callers receive only readonly CandidateStream inspection.
No socket, file, timer, thread, authentication or world operation is introduced.
Transport callbacks remain trusted and nonblocking under the M13 contract.

## Construction and reservation accounting

ConnectionLimits independently caps maximum_connections, reserved input/output/
scratch byte totals, reserved output frame slots and maximum_transient_bytes.
new(candidate, stream, scratch, limits) validates candidate and per-driver bounds,
checked multiplication of each resident reservation by maximum_connections, then
separate aggregate caps before allocating. Invalid schema/configuration, arithmetic
overflow, reservation caps and slot-allocation failure have distinct ManagerBuildError
variants Schema, InvalidLimits, ReservationOverflow, ReservationLimit and
AllocationCapacity. Zero connections are permitted with valid driver configuration.

ReservationSummary (reservations()) reports input_bytes, output_bytes, scratch_bytes,
output_frames and transient_bytes. Resident totals charge the complete configured
driver buffer/queue reservation for every slot, including vacant capacity and closed
unretired owners. Output frames count separate frame metadata slots, not bytes. One
simultaneous candidate encoder is additionally bounded conservatively by
2*maximum_status_json_bytes+5+maximum_frame_body_bytes+3: JSON String, prefixed
payload and final framed output. This transient allowance is checked independently,
including zero-connection construction, and is not multiplied by slots because sweeps
execute one driver at a time. Driver admission itself is serialized and reserves only
its configured buffers; fixed-slot storage is fallibly reserved before slot creation.

These are logical byte/slot upper bounds, not exact allocator or process-memory quotas.
Allocators may overreserve, slot/frame descriptors have ordinary Rust layout overhead,
and transport-owned T memory, caller event storage, borrowed status text, callback cost
and external buffers are excluded. No data-dependent transport size can be inferred
from T. Admission cannot bypass configured caps; repeated calls are not a global CPU
quota. Admission scans at most the fixed slot count, even when capacity is exhausted.

## Admission, handles and ownership

admit(T) selects the first vacant non-exhausted slot and constructs its driver before
assignment. Success returns ConnectionHandle and transfers T to the manager. Capacity
or driver-construction failure returns AdmissionError { transport, reason }, allowing
the caller to recover exactly the supplied transport. count() includes all admitted
owners, including closing/draining/closed connections until explicit retirement.
No connection is automatically retired, dropped or replaced during a sweep.

Slots start at generation1. inspect/cancel/retire reject stale or out-of-range handles.
retire requires an explicit stream close reason and no queued output frames; an open
or draining owner returns NotClosed unchanged. Accepted retirement returns T exactly
once and increments generation with checked_add. If generation u64::MAX cannot
advance, that slot is permanently exhausted while the transport still returns normally.
It can never be readmitted, preventing handle reuse/wrap. The public handle fields
may be forged by callers; every lookup validates slot, generation and occupancy.
Handles are manager-local, without a manager identity or cryptographic capability:
the same slot/generation values in another manager can name that manager's owner.

cancel explicitly delegates to driver.cancel, clearing pending input/output and setting
StreamCloseReason::Cancelled. CancelReport reports discarded input, remaining unsent
output bytes and output frame count; it does not claim rollback of external sends or
physical transport closure. Repeated cancellation overrides the close reason to
Cancelled again and reports current (usually zero) pending lengths. A cancelled owner
is eligible for explicit retirement. Cancellation does not return T or remove its slot.
Dropping the manager/transport can drop owned state; this API cannot guarantee callback
effects, data preservation or connection behavior after ordinary drop/termination.

## Bounded round-robin sweep

sweep(status, SweepBudget, &mut [Option<ConnectionEvent>]) writes bounded caller storage
and returns SweepReport { slots_visited, events_written, usage }. SweepBudget contains
maximum_visits, per_connection DriveBudget and aggregate DriveBudget. At most
min(maximum_visits, fixed slots) slots are visited, counting vacant/exhausted slots,
with no slot visited twice in a sweep. Zero visits leave the cursor unchanged.
Partial sweeps resume at the next unvisited slot. Full cycles rotate the next starting
slot one beyond their original start, so a scarce aggregate credit does not permanently
favor the same first owner. cursor() exposes this next start.

Before any cursor/event/callback mutation, EventCapacity checks that caller storage
can hold min(visits, current admitted count) events. This conservative bound may exceed
the actual occupied visited slots. Checked visits*per-driver input cap+aggregate
maximum_read_bytes preflights discard-counter representability, returning BudgetOverflow
on failure. Errors leave event storage, cursor and owned driver/transport state unchanged.

Every visited admitted owner is driven once, with each operation/byte/frame budget
equal to min(local cap, remaining aggregate cap). Actual DriverReport usage is then
charged to shared counters. Earlier owners retain their effects when later owners
fail, become Pending or exhaust credit. Closed owners still occupy capacity and can
report Closed without callbacks; no hidden cleanup is performed. Pending cannot spin
because each owner is visited once and each driver suppresses direction retries per call.
Even with exhausted global credit, remaining visits report bounded zero-credit progress
and advance the cursor. This is bounded opportunity ordering, not equal work/bytes,
scheduler fairness or guaranteed runtime latency.

ConnectionEvent carries handle and complete DriveReport, including stop/fault reasons.
SweepUsage counts read/write operations and accepted bytes, frames/frame_bytes and
discarded_input; stream close_reason remains inspectable. Events are written contiguously
in visit order only for occupied slots. Only the first events_written cells are valid
for that sweep; cells beyond that prefix are left untouched, so callers must not treat
old values as fresh events. No Vec allocation occurs for sweep reports or events.
No transport is exposed mutably and no owned output acknowledgement bypass is added.

The discard preflight accounts for each visited owner's prior input plus all accepted
aggregate read bytes. Per-driver terminal-close/abort accounting prevents double count;
subtractive shared caps bound the other counters before addition. Output metadata and
retained-byte policies remain M12/M13. An aggregate sweep is not a transaction across
connections: accepted callback effects and previously acknowledged bytes cannot roll
back. Normal drain, protocol fatal close and transport faults retain their distinct
stream/driver reports. There are no clocks, timeouts or network acceptance policies.

## Evidence and provenance

World team authored connections.rs and this document from the owner's frozen M14
contract. Lead owns cancellation/module interfaces and compile validation, simulation
independent fixture source, protocol independent read-only review. This team performs
no compilation, tests, callbacks/runtime, sockets/filesystem fixtures, installation,
implementation/data imports or deployment. Source/compile evidence is not transport
interoperability. M11/M12/M13 candidate evidence and original-policy limits still apply.
Authored work is GPL-3.0-only; prior exposure remains in PROVENANCE.md without a legal
clean-room claim.

Lead/protocol/simulation read-only production review found no required correction
after the full-cycle starting-slot rotation was adopted. World-team read-only review
of ten independent connection fixture bodies found no behavioral correction: exact
resident/transient caps, rejected admission ownership, handle reuse/staleness, sparse
cursor visits, rotating scarce-credit opportunities, shared/local counters, explicit
drain retirement, cancellation and event preflight/prefix behavior match source.
Lead separately requested removal of an expect_err lint violation in fixture source;
simulation reports it replaced with explicit Result matching without behavioral change.
Generation exhaustion is established by the reviewed checked retirement branch;
these public fixtures do not reach u64::MAX generations. No callbacks/test/compiler
execution by this team; source/compile evidence is not transport runtime proof.
