# Original socket-free candidate stream

CandidateStream privately owns the narrow Java26_3StatusCandidate, copied uncompressed
frame limits, bounded receive Vec, bounded VecDeque of complete output frames with
front offsets, unsent/retained byte counters, EOF latch and optional close reason.
It performs no socket/file I/O, transport writes, timer/deadline management, world
access, authentication or deployment. An external driver must bound its own buffers,
choose budgets, supply status and explicitly acknowledge only successfully sent bytes.

## Construction and input

new(CandidateLimits, StreamLimits) first validates the candidate schema, returning
StreamBuildError::Schema on failure. Stream bounds are independent original policies:
input1..=candidate body cap+3, output bytes1..=2*(body cap+3), output frames1..=2.
Invalid ranges/checked arithmetic failure return InvalidLimits. The full configured
receive capacity and output queue slots are reserved fallibly before returning;
reserve failure returns AllocationCapacity. Frame prefix cap is three bytes and
the body cap is copied from CandidateLimits. Allocators may reserve more capacity
than requested; these are logical length/slot bounds, not exact heap byte quotas.

push_input accepts all bytes or none. Closing has precedence over InputEnded, then
InputCapacity. It checks remaining credit before extending the pre-reserved Vec.
Empty pushes are accepted only while input is open. input_len reports retained
unprocessed bytes; input_remaining is zero after EOF or closing. end_input latches
EOF and prevents further pushes without clearing pending input. It alone performs
no parsing or close transition. phase exposes only the candidate phase; close_reason
is independent and may be set while the last accepted candidate phase remains open.

## Process budgets and state commit

process(StatusInfo, ProcessBudget) returns ProcessReport { frames, bytes_consumed,
bytes_discarded, stop }. A closing stream immediately returns Draining if output is
queued, otherwise Closed, without parsing. In an open stream, frame-count budget
is checked before byte budget, before the next frame decode. Zero budgets therefore
stop immediately. Complete input frames count including their length prefix. A frame
larger than the remaining byte budget returns ByteBudget without consuming it.
Budget exhaustion can defer EOF observation to the next process call.

Incomplete transport returns NeedInput while room/input remains open. A full receive
buffer with an incomplete frame closes InputFrameCapacity. EOF with residual incomplete
bytes closes TruncatedInput. Empty EOF closes InputEof and preserves queued output.
Invalid framing closes Session(Wire(error)). Framing errors are recognized before
queue backpressure; complete frame budgets are recognized before payload inspection.

For AwaitRequest/AwaitPing, a full output frame queue returns OutputBackpressure
before candidate payload parsing. Otherwise a clone of the candidate stages receive
against exactly the complete frame. Receive errors close Session(error). A successful
handshake queues nothing. Status/pong output larger than the whole output byte cap
closes OutputFrameCapacity. Output that individually fits but lacks aggregate retained
byte credit returns OutputBackpressure: staged output is dropped, input and candidate
phase remain unchanged. A later call may retry with different supplied StatusInfo;
no response identity is committed until credit succeeds.

Only after exact actual output length fits available credit is the owned frame queued
in a pre-reserved slot, the staged candidate committed and the input prefix removed
exactly once. Report frame/byte counters then advance. Input compaction is bounded by
receive capacity per accepted frame; it is not an unbounded drain loop. Candidate
cloning copies its small private state/schema and allocates no buffer. The candidate's
JSON/frame encoding retains its own bounded fallible allocations; receive/queue pushes
do not grow beyond the reservations. Backpressure retries may regenerate/drop a bounded
response, so budgets do not imply a global CPU quota across repeated calls.

## Output credit and closure

peek_output borrows only the unsent front slice. output_bytes counts all unsent bytes;
retained_output_bytes charges the full Vec length of every queued frame until that
frame is fully popped. A partial acknowledgement reduces unsent credit but does not
refund retained credit. queued_output_frames includes partly acknowledged frames.
consume_output accepts only a count within the current front slice, without mutation
on TooManyBytes. Zero is accepted with a front frame and returns NoOutput otherwise.
It never consumes across frame boundaries. Full front acknowledgement pops precisely
that frame and refunds its entire retained charge; earlier sends are not duplicated.
The driver must not acknowledge bytes that transport did not successfully send.

PongComplete preserves queued response/pong for Draining, clears/discards trailing
receive bytes and rejects future pushes. This is an original close-after-pong policy.
InputEof preserves output for normal drain only after complete buffered frames have
been processed. Fatal Session, TruncatedInput, InputFrameCapacity and OutputFrameCapacity
close clears pending receive and output buffers; abort_transport always clears both
and sets TransportFault, overriding any earlier reason. process on a closed/draining
stream cannot advance candidate state. Output consumption remains available during
draining; once its queue empties process returns Closed with the same reason.

bytes_discarded counts current receive bytes cleared by the process close, including
bad/trailing data; it does not count discarded output or earlier accepted input.
Successful frames earlier in a call remain committed after a later fatal error.
Pending unsent output is discarded on fatal close, but externally acknowledged bytes
cannot be rolled back. This is per-frame candidate staging, not whole-call/transport
transactionality. Stream closure/EOF/backpressure and abort rules are original operator
policies distinct from M11's supplied field/cap facts. Strict matching, echo, order,
UTF8 and malformed VarInt policy gaps still apply; no socket interoperability or full
release support is claimed. Broad target resolution remains fail-closed.

## Evidence and provenance

World team authored stream.rs and this document from the owner's frozen M12 contract.
Lead owns Clone derives/module wiring/compile validation; simulation owns independent
source fixtures and protocol owns read-only review/login planning. No compiler, tests,
runtime, socket/file fixture operations, installs, implementation/game data import or
deployment performed by this team. Source and compile evidence cannot establish actual
transport acknowledgement, scheduling, timing or client/server behavior. Authored work
is GPL-3.0-only; broader prior exposure remains in PROVENANCE.md, without a legal
clean-room claim. Candidate provenance/fact limits remain in the M11 documents.

Lead and simulation read-only production reviews found no required correction.
World-team read-only review of ten independent stream fixture bodies found no
required correction: fragmented prefixes/bodies, coalesced drain/tail discard,
zero/exact process budgets, retained partial-ack credit, frame-slot backpressure,
front-only acknowledgement, normal/truncated EOF, full incomplete input/output
capacity fatal close, framing-before-queue versus payload deferral and transport
abort counters agree with the implementation. These fixtures remain authored
source/compile evidence; this team did not execute them.
