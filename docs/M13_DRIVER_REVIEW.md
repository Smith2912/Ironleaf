# M13 callback driver review

## Scope and evidence

This milestone drives the original opt-in status stream through caller-supplied
read/write callbacks. The adapter owns stream and bounded scratch memory; it is
not a socket listener, process, client or encrypted/login connection. Review is
source-only: no callback fixture, test, compiler, socket, filesystem scenario,
runtime, installation or new external schema retrieval was executed by this
worker. Existing candidate-source provenance and compatibility limits remain in
[PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md).

## Review contract

One drive call must share complete-frame count/byte credit across every internal
stream processing call. Read/write operation and transferred-byte credits are
separate and offered spans are clamped before callbacks. Pending permits one
attempt per direction per drive, rather than a busy retry. Positive read/write
counts must fit their offered slices. Read zero is an invalid callback result;
EOF is explicit. Write zero is fatal. Closed drivers perform no further I/O.

Only actual successful writes acknowledge the current front output slice.
Partial progress and faults cannot retract external callback effects or replay
acknowledged output. Backpressure must prevent additional input admission until
processing/output progress permits it. EOF must preserve normal queued drain;
fatal callback errors deliberately abort owned buffers. These are callback and
original state policies, not operating-system or Minecraft conformance evidence.

## Source review

Read-only production review covered frozen
`crates/ironleaf-java/src/driver.rs`, its module export and the production contract
in [M13_DRIVER.md](M13_DRIVER.md), plus all ten bodies in
`crates/ironleaf-java/tests/driver.rs`. No source blocker or required fixture
correction was found; no executed assertion is implied. Lead compile evidence
is separate from this worker's source review.

Construction rejects scratch zero or above the stream input cap, constructs the
validated stream, then reserves initialized scratch fallibly. Only a read-only
stream accessor is exposed. Each drive iteration processes first with remaining
frame count and consumed frame-byte credit derived from the same call report;
credit is never reset between reads/writes. Processing exhaustion can still allow
already queued output writes but cannot admit another read.

Read/write attempts include Pending, EOF, invalid results and faults in operation
credit. Offered read spans are the minimum of scratch, input remaining and read
byte credit; writes borrow only the current output front and clamp to write byte
credit. These spans are nonempty whenever callbacks are called. Accepted positive
counts alone advance byte totals. Invalid counts cannot be used for indexing or
acknowledgement. A caller must honor the reported contract; callback-internal
effects on invalid/fault results cannot be audited or undone by this adapter.

Writes have priority. Pending suppresses that direction for the rest of the call;
a Pending write can still allow a bounded read if processing says NeedInput.
Actual OutputBackpressure prevents reads. Writes acknowledge only returned bytes
and reuse the advanced front offset, retaining M12's whole-frame credit policy.
An explicit EOF ends input and returns through processing to normal drain or
truncated fatal close. Read zero is InvalidReadCount; write zero is WriteZero.

Callback faults abort owned stream buffers and report only currently buffered
input in addition to already reported terminal discard. Earlier accepted frames,
reads and externally written bytes remain reflected in the report and cannot be
rolled back. Fatal driver close is terminal for later callbacks. Normal queued
closure reports Draining even with exhausted work or Pending write; fully closed
processing returns Closed before callbacks. Otherwise Backpressure precedes work
exhaustion, and Pending describes a direction wait when credit remains. The stop
value alone is therefore not a complete accounting record; callers retain totals,
Pending flags, stream close reason and optional driver fault.

All scheduling/operation bounds are per drive. Callbacks must themselves be
nonblocking and enforce host costs; repeated calls, wall time, concurrent owners,
external buffering and platform outcomes require a separate caller policy.

The authored script records offered spans and successful acknowledged bytes,
splits input to destination capacity and supplies explicit Pending/EOF/fault/
invalid-count outcomes. The ten bodies cover scratch bounds, one-byte fragmented
and coalesced exchange, partial-front writes, shared/zero/short processing credit,
read/write byte and operation caps, Pending suppression across turns, no read
ahead under backpressure, normal versus truncated EOF, invalid counts and faults
after earlier progress, and no callbacks after close. Literal candidate input
and independently authored status/framing helpers support the assertions; this
is neither an external transport oracle nor runtime evidence. Fault fixtures
explicitly retain one earlier acknowledged byte and three previously accepted
frames without pretending to undo either.

## Coherent next transport boundary

A bounded connection manager can own a fixed admitted connection set, assign
stable owner handles, share global and per-connection work credit, and schedule
fair bounded turns. It needs explicit accept/reject, timeouts, cancellation,
half-close/drain/fault retirement and owner-visible close reports. Socket adapters
must map platform nonblocking outcomes to the callback contract without hidden
retry loops or unbounded queues. Listener addresses, socket options and runtime
observations require separately authorized host integration, not an operator
command helper or implicit process launch.

Keep that transport work parallel to the finite LOGIN/CONFIGURATION/PLAY schema,
reviewed authentication/crypto/session-service/privacy dependencies and lawful
release registry/world-data gates in
[JAVA_CONNECTION_ROADMAP.md](JAVA_CONNECTION_ROADMAP.md). The manager would make
bounded status transport integration concrete; it would not supply missing
login, security, play bootstrap, world generation or compatibility evidence.
