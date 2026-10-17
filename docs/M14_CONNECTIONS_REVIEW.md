# M14 bounded connection ownership review

## Scope

Independent review is limited to original contract, production and fixture
source. The connection manager owns callback transports and candidate drivers;
it does not listen, open sockets, run timers or authenticate players. No runtime,
test, compiler, callback/transport execution, filesystem scenario, installation,
deployment or external source/schema retrieval was performed by this worker.
Existing candidate provenance and login/configuration/play/data gates remain in
[PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md) and
[JAVA_CONNECTION_ROADMAP.md](JAVA_CONNECTION_ROADMAP.md).

## Independent review contract

Admission must calculate and check aggregate logical reservation before driver
allocation or ownership acceptance. Capacity/arithmetic/allocation rejection
must return the supplied transport. Stable slot/generation handles must reject
stale ownership after retirement/reuse, with overflow failing closed. Cross-manager
identity requires a separately specified mechanism and cannot be assumed from
slot/generation values alone.
Explicit cancellation and closed retirement must return each transport once;
Pending or draining state alone cannot authorize silent retirement.

Round-robin work must have independently bounded visits and share every global
read/write operation/byte and processing frame/byte credit. Each visit must clamp
to both remaining global credit and per-connection credit. Reports and any
collection allocation must be preflighted fallibly before callbacks. Fairness
means bounded deterministic visit rotation under the stated source policy, not
wall-clock fairness, equal bandwidth or a guarantee against a blocking callback.

## Source and fixture review

Read-only review covered frozen `crates/ironleaf-java/src/connections.rs`, the
module export, production contract in [M14_CONNECTIONS.md](M14_CONNECTIONS.md),
lead's cancellation additions in `driver.rs`/`stream.rs`, and all ten bodies in
`crates/ironleaf-java/tests/connections.rs`. No source blocker or required fixture
correction was found.
Lead compile evidence remains separate and no runtime claim is implied.

Construction validates candidate and stream/scratch configuration, then checks
each input/output/scratch/queued-frame cap multiplied by configured slot count
before manager or driver allocation. Products and the transient allowance use
checked arithmetic. The separate conservative one-driver transient allowance is
`2 * maximum_status_json_bytes + 5 + maximum_frame_body_bytes + 3`, accounting
for concurrent JSON, string-prefix payload and framed output logical bytes.
Drivers are processed serially. Closed but unretired owners still occupy slots;
admission checks a free nonexhausted slot before fallible driver construction and
returns the supplied transport on capacity or driver failure.

Reservations describe logical lengths/queue entries and one temporary builder,
not a full physical heap quota. Slot/queue object storage, allocator overcapacity,
caller event/status/transport memory and callback-owned buffers are separate.
Zero configured slots admit nothing; configuration and transient-policy validation
still apply. Fixed slot allocation itself is fallible, including size/capacity
overflow. No automatic admission recovery or transport drop is invoked on a
returned rejection.

Handles publicly identify slot/generation within their originating manager.
Lookup requires occupied matching generation; they are not unforgeable tokens
or cross-manager identity. Cancellation reports current buffered input, unsent
output bytes and output frame count, clears both retained/unsent queue credits
and records Cancelled. It preserves transport custody until retirement. Repeated
cancellation reports zero buffers and deliberately overrides earlier close reason.
Retirement rejects open or queued-draining owners, then takes and returns the
transport once. Checked generation increment invalidates old handles; exhausted
u64 generation permanently disables that now-empty slot instead of wrapping.
Caller drops/process exit remain outside explicit-return ownership guarantees.

Sweep limits slot visits to the configured slot count. Empty and closed slots
count as visits; only occupied slots emit events. Caller event capacity is checked
conservatively against `min(visits, count)` before callback/cursor/event mutation.
Only the reported event prefix is overwritten; callers must ignore old tail
entries. A checked bound for prior visited input plus aggregate read bytes
preflights discard-counter overflow. All six local operation/byte/frame credits
are clamped to remaining aggregate credit before each drive; result accumulation
therefore stays within those global bounds. No report allocation occurs in sweep.

Partial sweeps resume at the next unvisited slot. A complete nonzero slot cycle
sets the next start to the previous start plus one, wrapped, so scarce credit
does not always go to the same first owner. Zero visits leave the cursor alone.
This establishes rotating first opportunities under repeated calls, not equal
throughput, a wall-time bound or service if callers never sweep/provide credit.
Each owner receives at most one drive per sweep; callback trust/nonblocking and
driver admitted-work-versus-total-CPU limitations remain explicit. Cancellation
and retirement have no callbacks and sweep never retires owners implicitly.

The ten fixture bodies independently script bounded callback input and record
transport identity/call counts/acknowledged bytes. They cover exact/one-below
reservation caps and transient arithmetic, checked product overflow, zero-slot
admission rejection returning unchanged transport, stale/out-of-range handles,
sparse visits/zero visits, scarce-read-credit full-cycle rotation, local/global
byte and frame sharing, drain-before-explicit-retire, cancellation custody,
preflight event/overflow rejection and untouched event tails. They do not force
allocator failure or u64 generation exhaustion; those branches are reviewed in
production source only. Scripted source is not callback execution, heap profiling,
fairness measurement or interoperability evidence.

## Next coherent boundary

The parent's latest steering chooses M15 original bounded login codecs and a
fail-closed transition, replacing the earlier tick-deadline proposal. It will
require separately relayed finite pinned field evidence, explicit original caps
and provenance review. Codec representation does not implement authentication,
crypto, session verification, full login acceptance or configuration/play.

Idle/drain deadlines and a separately authorized nonblocking host listener remain
transport requirements; they are not added implicitly by M14 or the login plan.
Any eventual caller-tick policy needs monotonicity/overflow checks, explicit
progress/expiry rules, bounded inspection and custody of retired transports.
Real timers, sockets and runtime compatibility observations remain separate
authorization/evidence gates. Login/security/data evidence work is a coherent
server path rather than more operator helpers.
