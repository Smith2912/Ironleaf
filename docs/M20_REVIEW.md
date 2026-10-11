# M20 connected intent review

## Scope and review criteria

Independent read-only review will cover the bounded original intent parser,
trusted-caller actor binding, queue/execution contract and frozen fixture source.
Parsing must not establish identity, authentication, permissions or trust.
Complete input validation, independent caps and fallible reservation must precede
published intent; operation and query admission credits must accurately state
their conservative scope. Backpressure and whole-batch rejection must preserve
pending custody. Accepted serial failures and cancellation must distinguish
discarded pending intent from earlier actor/world effects. Stale handles/results
must not silently address a new owner.

This is an original library boundary; Minecraft login/configuration/play,
authorization and release physics/data remain gated. No compiler, test,
filesystem scenario, callback/provider/HTTP, runtime or external research is
performed by this reviewer.

## Production review

`crates/ironleaf-integration/src/actor_intents.rs`, producer contract
[M20_ACTOR_INTENTS.md](M20_ACTOR_INTENTS.md), and nine independent fixture
bodies were read without a required correction. Fixtures were initially reviewed
at `docs/staging/m20_actor_intents.rs` before their lead-owned promotion into
`crates/ironleaf-integration/tests/actor_intents.rs` after M19 publication.
Read-only review also covered the exported internal actor-frame enqueue helper in
`lib.rs` and two lead bodies in `tests/actor_intent_frame.rs`, for eleven bodies
total. No required correction was found in those additions.
M19 publication is separate; this report does not imply runtime acceptance.

Parsing borrows a complete exact thirteen-byte original payload and allocates
nothing. Kind zero carries three signed big-endian i32 displacements; kind one
carries three unsigned big-endian u32 transfer fields. Reading those fixed bits
through i32 then casting to u32 preserves the intended unsigned values. Unknown
kind, incomplete fields and trailing bytes reject before any binding or queue
change. Zero count and arbitrary slot values remain structural inputs for later
inventory validation; the parser establishes no identity, revision, permissions,
session UUID, connection association or Minecraft packet interpretation.

Trusted callers supply the private actor handle and expected revision to queue
push. Capacity checks and fallible reservation precede push. No parser or handle
possession authorizes an operation; host policy must establish the association.
The caller also selects the Actors owner and WorldSession on every advance; this
queue is not bound to a world or authenticated connection. Fixed caller-selected
solid-state equality supplies original collision policy without an arbitrary
external collision callback in this dispatch path.

Advance checks complete batch count, checked next queue step, checked sum of the
configured maximum query count for each Move, sufficient operation/query credits,
and fallible exact outcome reservation before changing any credits, queue step or
actor. Preflight failures preserve all pending intent and actor contents. Once
accepted, the whole batch's conservative credits are charged before serial FIFO
dispatch. Invalid, stale, blocked or early-failing moves still consume their full
query reservation; unused credits are not refunded. Transfers reserve an operation
but no world query. These are admission credits, not measured CPU/memory quotas.

Each accepted command yields a result with queue-local step, ordinal and complete
handle. Individual actor errors consume that intent and charged credits while
earlier successes remain; results are not a batch transaction or a replay/auth
proof. Empty accepted advance increments step. cancel_all reports and discards
pending commands only, without reversing earlier actor changes, step history or
credit charges. Original revision and handle checks remain delegated to Actors.
Caller Drop/process loss can still discard queued intent or unhandled results.

The connected helper decodes one bounded uncompressed original ID2 frame and
then the exact operation payload before queue push. Host arguments alone supply
handle and expected revision. Consumed-byte acknowledgement follows successful
queue admission only; incomplete, malformed and full-queue rejection leaves
pending intent unchanged. Coalesced input acknowledges the first frame length,
not subsequent bytes. The fifteen-byte literal fixture encodes original internal
fields and establishes no Minecraft packet ID or host authorization rule.

## Fixture and evidence limits

Nine source bodies cover literal signed/unsigned fields and every truncated
boundary, generated collision followed by revision-dependent inventory transfer,
stale revision and zero-count errors, whole operation/query-credit rejection,
independent step cap and query arithmetic overflow, queue full/cancellation/empty
step, retired/reused/foreign handles, unavailable boundary motion followed by a
same-revision transfer, and query/distance failures without reservation refund.
They preserve the distinction between unchanged actor contents on a returned
operation error and accepted earlier effects. Queue-step MAX and allocation faults
are source-reviewed rather than forced by these bodies. None of the source
assertions or filesystem scenarios was executed by this worker; compile validation
is separately lead-owned.

Two additional connected source bodies cover coalesced frames bound to different
host-selected actors/revisions without executing actor changes, and incomplete,
unknown ID, empty/trailing payload and queue-full failures preserving intent and
actor revision. All eleven bodies remain source evidence without execution.

Fixed-size parsing and logical queue/result bounds do not establish aggregate
physical heap quotas, measured CPU/time fairness, permissions or replay resistance.
No external implementation, generated game data or new research was consulted for
this review. Authentication stays fail-closed; original movement, opaque state/item
identities and generated terrain remain separate from exact-release login,
configuration/play, data/physics/worldgen and runtime acceptance gates.
