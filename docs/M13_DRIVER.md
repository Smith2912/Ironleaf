# Original socket-free transport callback driver

TransportDriver privately owns CandidateStream and an initialized bounded scratch Vec.
CandidateTransport supplies read(&mut [u8])->ReadResult and write(&[u8])->WriteResult
or the unit TransportFault. The driver uses no sockets, std::net, std::io, filesystem,
timers, threads or scheduler. Callbacks are trusted external boundaries: they must be
nonblocking, honor the offered slice/count contract and report only acknowledged writes.
The driver cannot enforce callback deadlines, external memory use or side-effect cost.
It is an authored adapter, not a network service or release interoperability result.

## Construction and ownership

new validates maximum_scratch_bytes1..=StreamLimits.maximum_input_bytes first, then
constructs CandidateStream, then fallibly reserves and initializes exactly that many
scratch elements to zero. Failures are DriverBuildError::InvalidLimits, Stream(error)
or AllocationCapacity. The stream's independent caps remain enforced. Allocators may
overreserve physical capacity; logical lengths are bounded, not exact heap quotas.
stream() exposes only &CandidateStream: callers cannot inject input, acknowledge output
or bypass the driver's budget/state sequencing through a mutable escape.

## Deterministic drive order and budgets

DriveBudget independently bounds read/write callback operations, accepted read/write
bytes and complete-frame processing. DriveReport exposes those counters, processed
frames/frame_bytes, discarded_input, actual per-direction Pending flags, an optional
DriverFault and DriveStop. Processing bytes include complete-frame prefixes. All
credits are shared across the entire drive call, including callbacks and subsequent
process passes; they never reset inside the loop.

Every loop first calls stream.process with remaining frame/byte credits and adds its
accepted/discarded counters. Closed returns immediately without I/O. Otherwise output
writes have priority: if a front frame exists and write operation/byte credit remains,
and no write Pending occurred this call, offer only its current front slice clamped
to remaining write bytes. No output copy or scratch staging occurs. Charge one write
operation before invoking the callback, including Pending and errors. Bytes(n) with
0<n<=offered is acknowledged through consume_output(n) only, then added to write_bytes.
Zero writes are WriteZero; over-offer counts are InvalidWriteCount; errors are WriteFault.

Read is attempted only when the last process result is NeedInput, input credit and
read operation/byte credit remain, and read has not returned Pending this call. The
initialized scratch destination is clamped to scratch length, stream input credit and
remaining read bytes. Charge one read operation before invoking the callback, including
Pending, EOF and errors. Bytes(n) requires0<n<=offered; the validated bytes are admitted
all-or-none to the stream and added to read_bytes. Zero/over-offer counts are
InvalidReadCount; callback errors are ReadFault. Eof latches stream end_input; it does
not count as read bytes. An unexpected consume/push error is Invariant.

Any attempted I/O resumes the loop with shared remaining processing credit. Pending
marks that direction and prohibits another attempt in the same drive call, without
blocking the other direction. Thus a Pending write may permit bounded reads only if
the process result is NeedInput. Reads never occur while output backpressure is the
process stop or while processing budgets are exhausted. Existing output can still be
drained with zero processing budget. Flags are true only after an actual Pending,
and reset on the next drive call. Zero/exhausted credits never invoke a callback.

## Completion, faults and visibility

When no further callback is possible, stop priority is: Draining for a closing stream
with queued output; Backpressure for process OutputBackpressure; WorkBudget for
FrameBudget/ByteBudget, NeedInput with exhausted non-Pending read credit, or existing
output with exhausted non-Pending write credit; otherwise Pending. Closed has earlier
priority immediately after process. A process/session fatal close is represented by
Closed plus the stream close_reason, not DriverFault, because it is not a callback
contract failure. EOF/Pong normal close retains queued frames for draining per M12.

Read/write/count/invariant faults add the current receive length to discarded_input,
abort_transport (clearing receive/output queues and retained credits, overriding the
stream reason to TransportFault), then return DriveStop::TransportFault with the
per-call fault tag. Earlier processed input/output acknowledgements remain in report.
A terminal stream close already clears its receive bytes, so a subsequent drain-write
fault adds zero rather than counting them twice. Future calls see the closed stream
and perform no I/O; the fault tag is per-call, while close_reason retains TransportFault.

The driver does not roll back callback side effects. Pending output discarded after a
fault cannot retract bytes already externally acknowledged, and a faulty callback may
have uncertain external effects. Returned errors/count validation do not prove what
an external transport actually sent/read. Initialization prevents exposing uninitialized
scratch bytes, but honest content/count reporting is still the callback's responsibility.
No retry, connection lifecycle, ownership across transport shutdown, authentication,
timeouts or actor/world persistence is added. There is no automatic callback execution
in validation; test scripts remain source-only.

## Bounds, evidence and provenance

Per-call loop progress consumes a bounded callback operation or accepted frame; each
direction can report Pending only once. Receive/scratch/queued bytes and frames retain
M12 logical caps. Buffer compaction, candidate JSON allocations and repeated bounded
backpressure generation retain their M12 limits; callback cost/status creation and
caller repetition are not global CPU/time quotas. Checked remaining-credit sequencing
keeps processed and accepted-byte counters within budgets before addition. A fatal
input discard is counted once, independently of consumed frame bytes.

World team authored driver.rs and this document from the owner's frozen M13 contract;
lead owns module wiring/compile checks, simulation independent scripted fixtures and
protocol independent source review. This team performs no compiler, tests, callback
execution, runtime, sockets/filesystem fixtures, installs, imports or deployment.
Source/compile consistency does not establish scheduling or transport interoperability.
Stream/candidate original-policy and factual limits remain in M12/M11 documentation.
Authored work is GPL-3.0-only; prior exposure is in PROVENANCE.md, without a legal
clean-room claim.

Lead, protocol and simulation read-only production reviews found no required
correction. World-team read-only review of ten independent scripted driver fixture
bodies found no required correction: one-byte/coalesced reads, partial front writes,
shared processing budgets, operation/byte clamps, per-direction Pending, backpressure
without read-ahead, EOF/drain/truncation, invalid count/fault abort preserving earlier
acknowledgements and already-closed no-callback behavior match source. Neither these
scripts nor callbacks were executed by this team; evidence remains source/compile only.
