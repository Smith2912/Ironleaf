# M11 source review: narrow candidate handshake/status boundary

World-team scope is read-only review of authored ironleaf-java profile/session/status
and ironleaf-wire primitives/framing, plus the candidate adapter after its source
freeze. Lead owns all production changes; simulation owns independent fixtures;
protocol owns the packet/source ledger. This document is source-consistency evidence,
not runtime, interoperability or complete Java 26.3 support qualification. No tests,
compiler, runtime, sockets, installation, game archive or denied source were accessed
by this reviewer. Supplied bytecode-derived facts were received from the parent;
this reviewer did not independently inspect bytecode or expand that authorization.

## Review criteria

- Candidate constants must name their verified fact/evidence scope. The broad
  profile resolver must not imply that a narrow handshake/status path establishes
  login, configuration, play, terrain, storage or release-wide compatibility.
- Validate positive frame/string bounds and checked lengths before allocation.
  Incomplete frames must return no event/phase change; complete malformed payloads
  must reject without changing phase. Consume one frame and leave trailing frames
  to the caller, who must separately cap receive buffers.
- Handshake parsing must preserve protocol VarInt, borrowed hostname String,
  unsigned u16 big-endian port and intention VarInt field order, exact trailing-data
  rejection and explicit handling of supplied intentions 1/2/3. Unsupported login
  handling is separate from a verified status transition.
- Status output must escape caller text into structured JSON, bound escaped UTF-8
  bytes and UTF-16 units, check frame size before allocation and reserve fallibly.
  Count/fill passes must agree; no unbounded formatter, unchecked growth or raw JSON
  injection. Bounds must cover simultaneous buffers, not claim one-allocation output.
- Ping/pong must preserve signed i64 big-endian bits. Echoing, timestamp units and
  request ordering must be attributed to the right evidence/policy; do not infer
  semantic echo or milliseconds from a field called time.
- State changes must occur only after all payload/frame encoding succeeds. Transport
  must have no storage/world/session loading or mutation dependency/path. Keep
  callback/user status construction separate from transport state guarantees.

## Baseline authored source observations (before candidate freeze)

ExperimentalSchema.validate checks nonnegative/distinct packet and intention
numbers, positive bounded frame caps and representable string byte caps.
schema_for_target and the broad wire profile resolver currently remain
EvidenceRequired; no full target profile is resolved.

Session.receive decodes one borrowed complete frame, validates exact payload shape,
constructs a response and only then assigns phase. Errors/incomplete results leave
phase unchanged. Caller receive-buffer caps and deadlines remain external. Its
current strict protocol equality check, one request followed by one ping then closed,
and returning the input ping value are authored application policy; supplied field
facts alone do not prove these semantic rules or timestamp units.

Status encoding checks counts/nonnegative protocol, raw text bounds and escaped
JSON lengths before allocation. JsonBuilder's count pass stores no String; a second
identical render fills a fallibly reserved String. The prefix/payload and enclosing
frame are independently checked and fallibly reserved. Quote/backslash/control
escaping uses fixed stack storage, numeric output is bounded decimal u32 and JSON
samples are an authored empty list. Simultaneous temporary String, payload and final
frame remain bounded by configured output sizes; this is not a single-buffer encoder
or aggregate allocator guarantee. No returned encoding error commits phase.

Reader.string_utf8 uses a cloned cursor, a bounded declared byte length, strict UTF-8
and subtractive UTF-16 unit accounting before commit. Strict invalid-UTF8 and fifth
VarInt overflow-bit rejection are existing original policies, whose exact Java
acceptance relationship needs separate evidence. Generic uncompressed framing can
allow up to five prefix bytes under caller limits; any candidate's narrower release
prefix constraint must be supplied and checked independently.

ironleaf-java depends only on ironleaf-wire. ironleaf-wire has no world/storage
dependency. Reviewed session/status paths accept byte slices and StatusInfo only;
they cannot load/edit/checkpoint chunks, call host storage or mutate WorldSession.

## Supplied fact boundary and pending evidence

Parent-supplied pinned crosscheck: handshake ID0 has protocol VarInt, hostname
String maximum255, unsigned big-endian u16 port and intention VarInt with 1 STATUS,
2 LOGIN and 3 TRANSFER selecting login handling. Status request ID0 is empty,
response ID0 contains a JSON String maximum32767, and ping/pong ID1 carries signed
i64 big-endian time. This records received facts, not independent bytecode review.
String byte/unit rules and framing details were pending at assignment. Parent later
supplied the bounded factual crosscheck: hostname maximum255 UTF-16 units and765
UTF-8 bytes; status JSON maximum32767 UTF-16 units and98301 UTF-8 bytes; String
prefix is nonnegative VarInt byte length. Frame prefix occupies one to three bytes,
with body length1..2097151 including packet ID/payload and excluding that prefix.
Parent states secondary prose did not independently corroborate these caps. This
review relies on the parent's pinned factual crosscheck and does not upgrade it to
public-prose corroboration, direct archive review or complete release support.
No login/configuration/play implementation or game data/schema was imported.

## Frozen candidate review

Read-only review of candidate.rs and the updated private transfer selector found
no required production correction. CandidateLimits.reference_maximum supplies the
bounded frame/status byte maxima; new rejects zero or larger caller caps, pins
three frame-prefix bytes, hostname765 bytes/255 units, status32767 units and the
caller-reduced status byte cap. It uses protocol identity777 and supplied packet
IDs0/1 and intentions1/2/3, while the broad Target resolver still fails closed.
Caller hardening may reject inputs inside the reference maxima. Small valid caps
can prevent a response; response failure preserves the current phase.

Session.new_with_transfer is crate-private and validates a nonnegative distinct
selector before setting it. Experimental sessions retain no transfer selector.
Candidate transfer maps to UnsupportedTransfer after exact fields and original
protocol-equality policy; login maps to UnsupportedLogin. Both leave Handshake
unchanged and start no authentication. Exact field endian/shape, borrowed hostname,
empty request and signed-i64 pong output agree with supplied facts. Value echo,
strict malformed UTF-8/VarInt handling, strict protocol equality, one request then
ping then closed and chosen JSON structure remain explicit authored policies.
No timestamp units, broader server acceptance or client interoperability is proven.

Status renderer's complete escaped count and frame checks precede String/payload
allocation, then frame encoding succeeds before phase assignment. Fixed numeric
and escape buffers and fallible reservations bound each owned temporary; repeated
receive calls and external buffers remain caller-bounded. Candidate fields remain
private behind Session, and the Java/wire-only dependency boundary is unchanged:
no host/world load, edit, persistence or movement operation is reachable.

Supporting source at review: candidate.rs constructor/limits, session.rs private
transfer constructor/receive final phase assignment, status.rs encode_payload count
pass/frame preflight/reservations, and wire frame.rs/primitive.rs bounded parsers.
This team performed no compile or execution. Prior exposure remains documented in
PROVENANCE.md; this review asserts no legal clean-room status.

Read-only review of eight independent java26_3_candidate.rs fixture bodies found
no required correction. Literal handshake/protocol/port vectors and one-frame
consumption, directional response IDs, signed big-endian echo policy, truncated versus
complete malformed frames, phase preservation, strict protocol/login/transfer/order,
hostname byte/unit and invalid UTF-8 boundaries, trailing/negative lengths, escaped
output exact/below byte/frame caps and exact/below32767 UTF-16 units agree with source.
The fixture's escaped description contributes twelve JSON UTF-16 units, making its
fixed-overhead subtraction consistent. These authored vectors are source/compile
evidence, not captured traffic, Java/client/server execution or interoperability proof.
