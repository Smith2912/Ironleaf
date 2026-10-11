# M12 bounded candidate stream review

## Scope

This milestone adapts the opt-in original handshake/status candidate to caller
supplied input fragments and bounded queued output. It performs no socket/read/
write/process/network I/O. No tests, filesystem scenario, compiler, runtime,
installation, new schema fetch or imported implementation occurred in this review.
The connection roadmap is a separate requirements map, not an implementation claim.

## Required contracts

Input bytes, output retained bytes and queued frame count are independent bounds.
The caller provides per-call work budgets. Each complete frame uses a staged
candidate clone; response queue credit must be available before input consumption
and candidate state commit, preventing duplicate consumption after backpressure.
Partial prefixes and payloads remain pending until completed; EOF distinguishes
normal idle completion from truncated data. Output partial consumption does not
refund retained-byte credit until the complete front frame is removed.

Normal EOF and pong completion should drain queued output according to explicit
state policy. Fatal decode/state errors may discard queued data deliberately;
that differs from normal drain and must be documented and reported. No partial
write may create a duplicate response or permit mutation without queue admission.
Caller buffers, deadlines, actual I/O failures and repeated-call budgets remain
outside an in-memory adapter's guarantees.

## Source review

Read-only review covered `crates/ironleaf-java/src/stream.rs`, its public module
export, and all ten bodies in `crates/ironleaf-java/tests/stream.rs`. No source
blocker was found. These are source observations, not executed assertions;
compiler evidence is owned separately by the lead.

Construction validates candidate limits first, then bounds the input cap by the
maximum body plus three prefix bytes, output cap by twice that framed maximum,
and queued frames to one or two. Input and queue storage are reserved fallibly
before success. Smaller input/output caps are permitted original policy and can
close otherwise schema-valid traffic that cannot fit. Input push rejects the
whole supplied fragment before extending. This is a logical admission bound;
allocator capacity/overhead and caller-owned buffers are separate.

Processing checks frame/count budgets before candidate mutation. The complete
frame's prefix and body count toward consumed-byte credit. A staged candidate
decodes and constructs any bounded response; frame slots and actual retained
byte credit then precede queue insertion, candidate replacement and input drain.
Backpressure keeps the current frame and phase untouched. Earlier accepted frames
remain committed when a later frame fails; report consumption and discarded
trailing bytes do not imply batch rollback or replay.

Partial output acknowledgement changes unsent bytes and the front offset only.
Full retained credit and the slot return only when that whole frame is popped.
Too-large acknowledgements cannot span frames and preserve the current output;
zero acknowledgement on an existing frame does not remove it. Output vectors are
bounded individually by the candidate frame cap, but a temporary staged response
can coexist with retained output while byte-credit admission is checked. Queue
caps therefore describe retained queued data, not total transient allocation.

Incomplete prefix/body bytes remain pending. A full input buffer with an
incomplete frame closes as InputFrameCapacity; a malformed header closes before
queue checks. Payload/state validation can defer behind full output slots. Zero
work budgets defer even empty EOF handling until the caller allows progress.
Budgets count admitted complete frames/bytes, not every decoder/JSON operation
or repeated backpressure attempt; callers must bound retry rates and external
work, I/O, deadlines and concurrency independently.

Empty EOF preserves queued output for draining; nonempty incomplete EOF is fatal
and clears queues. Pong commits once, closes admission, drains response/pong and
reports discarded trailing input. Fatal decode/state/output-capacity errors and
explicit transport abort clear owned input/output. Already acknowledged external
bytes cannot be recalled. Close reason is authoritative even if the candidate
phase remains its last successfully committed nonclosed state after a fatal
error. Transport abort deliberately replaces any previous close reason.

The ten fixture bodies cover constructor/input caps, byte-fragmented multibyte
prefixes and payloads, coalesced exchange with trailing discard, zero/short/exact
work budgets, retained credit after partial writes, frame-slot backpressure,
front-only output acknowledgement, normal/truncated EOF, too-small input/output,
malformed traffic following accepted frames, deferred payload validation and
transport abort. Output comparison uses independently authored status/framing
helpers alongside literal ping bytes; it is not an external interoperability
oracle. No socket/filesystem scenario, test or runtime was run.

## Evidence boundary

M11 candidate fields and original strict protocol/order/echo/closure policies
remain unchanged. Full release resolution stays disabled; login/transfer/legacy,
authentication, compression/encryption, configuration/play and lawful registry/
world schemas remain absent. [JAVA_CONNECTION_ROADMAP.md](JAVA_CONNECTION_ROADMAP.md)
enumerates finite schema/security/data prerequisites that can progress alongside
transport rather than expanding unrelated helpers. No numeric packet or crypto
parameters are invented and no capture/service operation is authorized.
