# Fixed 60-second Railway playtest candidate

The deployed9e892c6 repair reached visible world entry, PlayerLoaded, ready and
Play; its next close was the intentional16-envelope diagnostic allowance. This
change introduces a distinct fixed Railway60 policy. Diagnostic constructors,
loopback development and protected-host policy retain their previous defaults.
Only the existing Railway composition selects Railway60, before login/native
construction. There is no client, command-line or environment budget override.
Policy metadata grants no authentication, identity, cleanup or runtime evidence.

| Resource | Railway60 |
| --- | --- |
| Authentication | Original10s from accept |
| Loading | Actual ready by accept+15s |
| Work | min(ready+60s, accept+75s) |
| Whole session | accept+78s, predeclared before authentication |
| Terminal reserve | Original3s within that whole lifetime |
| Play envelopes / total frames / model inputs / model operations |8192 each |
| Receive rate | Monotonic100 complete Play frames/s, burst200 |
| Polls / combined actual input+output bytes |16384 /16MiB |
| Native per direction |8192 attempted updates AND8MiB;4096 bytes/update |
| Incoming stage updates |Auth2 + Bootstrap1536 + Play6400 =7938 |
| Outgoing stage updates |Bootstrap64 + Play6400 + Shutdown1 =6465 |
| Stage bytes |Auth input8KiB; Bootstrap256KiB/direction; Play4MiB/direction; Shutdown512B |
| Keepalive | Up to8; first5s, cadence10s, reply timeout3s, one pending |
| Model scheduling |20Hz; catch-up1; missed ticks dropped |
| Worker / external watchdog |210s /TERM215s, KILL two seconds later |
| CPU / address space / descriptors / core dump |30CPU-seconds /1GiB /128 /0, unchanged |

The actual whole deadline remains unchanged through consumed authentication work,
profile borrowing, lifecycle, cancellation and native cutover. The legacy conversion
methods still use Diagnostic's30s guard. Explicit fixed-policy conversions permit
78s only when selected by the trusted composition. The same cutover policy must
match the NativeLogin before use, and the resulting sealed session's profile must
match the bootstrap before driver handoff. Online service/TLS/UUID restrictions,
provider/version/implicit-rejection checks and generation/attempt bindings remain.
The fixed78s profile derives its loading cutoff as whole−63s. Supplying a shorter
Railway deadline conservatively shortens that cutoff; production supplies accept+78s.
No late conversion creates a fresh now-plus-session lifetime.

The driver starts its60s work allowance only after actual batch receipt,
PlayerLoaded, teleport receipt and output drain. This only shortens the predeclared
accept+75s work ceiling. Ordinary polls stop at the work/loading deadline;
quiesce and the final bounded disconnect can drain under the original whole deadline.
The native backend's one-initialization-per-process guard remains intact. Each
physical connection still gets a fresh sequential worker and retained cipher pair.
No phase borrows credit; no native counter, cipher or consumed reservation resets.

Native update counters are wider checked-profile metadata and bytes have a separate
pre-call limit. Failed admitted calls remain charged. The old StageSegments API
remains Diagnostic; Railway's private fixed reservations count updates and bytes
independently instead of pretending thousands of4096-byte segments fit a4MiB quota.
Input4101, output262154 and outbox4 buffers remain bounded as before. A wider traffic
allowance does not allocate8MiB per direction or thousands of queued packets.

Every complete post-ready frame is rate/envelope charged before classification,
including tick end, settings, opaque chat notification and keepalive response.
Malformed/unsupported packets still refuse. Rate credit uses a monotonic host clock;
client tick-end packets do not tick the model or replenish budgets. Fixed-rate
burst boundaries, timestamp regression and exact aggregate caps are tested.

Before dispatch can mutate the model, the driver checks4096 bytes of combined
I/O headroom; the actual native action hook checks8 remaining Play output updates
and4096 bytes. This conservatively covers the fixed outbox, deferred action ACK,
one-time health and control output. Insufficient known quota refuses before world,
inventory, actor revision or sequence changes. Socket/provider failures after a
commit remain uncertain delivery, not rollback or a fabricated success receipt.
Shutdown separately preflights its full frame before staging, including above the
old2MiB driver limit and exactly at the new16MiB boundary.

Railway keepalive issuance can progress with buffered input, while honoring partial
output custody. The driver records how much input predated each probe; a reply with
a pre-probe prefix is refused, even if later output drain could otherwise make its
ID appear current. Fresh replies after that prefix drains remain legal. There is
no unbounded control/input drain loop or byte interleaving across partial frames.

## Qualification and invocation

Run the normal offline locked workspace and Railway-feature tests with the existing
qualified Linux OpenSSL3.5.9 installation. The new explicit long test is intentionally
ignored by default; run it separately with a hard external wall/CPU/memory bound:

```sh
cargo test --workspace --locked --offline
cargo test -p ironleaf-playtest-host --features railway-playtest --locked --offline
cargo test -p ironleaf-host --lib railway_real_sixty_seconds_supported_actions_and_graceful_deadline --locked --offline -- --ignored --test-threads=1
cargo test --manifest-path scratch/native-offline-candidate/Cargo.toml --features native --locked --offline -- --test-threads=1
cargo test --manifest-path scratch/native-offline-candidate/Cargo.toml --features native --locked --offline railway_retained_native_cipher_original_workload -- --ignored --test-threads=1
```

The two native commands must be separate processes. The native workload is ignored
in the ordinary suite because another existing test already initializes its native
owner. An initial combined run was refused by the unchanged one-init guard; both
fixtures pass in fresh processes. The guard was not reset or bypassed.

The real-time original scripted driver test ran for60.0569s under enforced30CPU-
second,1GiB address-space,128FD,zero-core and72s external wall limits. It consumed
0.228641 user +0.011381 system CPU-seconds and6236KiB peak RSS. It exercised20Hz
movement/tick traffic, actual placement/break effects, six keepalive replies and
real work-deadline quiesce/final closure. It used an original mock transport and
made no account, socket, game or reference-class call.

A separate original fixed-secret offline fixture used qualified Linux OpenSSL3.5.9
and the same retained AES/CFB8 contexts for2406 incoming and36 outgoing updates.
In a fresh process under the same CPU/address-space/FD/core limits and20s external
wall bound it passed in0.032893s, consuming0.016221 CPU-seconds, peak RSS6128KiB.
It creates no admission or game/account session. These are separate qualification
scopes, not an end-to-end TLS/authentication/client performance measurement.

Short tests additionally cover8192 native calls independently from the8MiB byte
limit, stage caps, precommit headroom,8192 gameplay/model allowances, rate bursts,
loading/work/whole deadlines, cancellation, partial output, early probe replies,
shutdown boundaries and unchanged Diagnostic behavior. Required check counts,
log hashes and independent review are in RAILWAY_60S_RESULTS.json and
RAILWAY_60S_REVIEW.md. The ignored long/native tests were explicitly run as above.

No worker resource limit needed expansion in these measurements. Actual hosted
network latency, service work, native callback scheduling and live client behavior
remain later deployment gates. Fragmentation, byte/rate abuse, blocked writes or
other failed checks can end an attempt before60s. The60s allowance is finite and
conditional; no retry/reset extends an attempt. Setup/resource/watchdog failure
still stops the service; ordinary one-connection exits still restart sequentially.

## Operator handoff and remaining gameplay

No merge or deployment is included. The parent must select the exact reviewed
candidate for a separately approved deployment using the existing Railway service,
UUID, TCP route and resources. No volume, credential, domain, route or image
publication change is required. The old/pumpkin volume is untouched.

The new static startup line identifies profile=railway60, whole_seconds=78,
envelopes=8192,frames=8192,polls=16384,cipher_updates=8192 and8388608 bytes/direction.
Expect actual loaded/ready/Play progress, ongoing supported actions and keepalive
acceptances, then a normal play-deadline around60s after readiness and bounded
closure. On earlier refusal retain the session budget and transport operation/
category/last-observed usage lines; they contain no identity, payload or key data.

Gameplay remains one editable chunk, a display-only empty/dark neighbor halo,
ground-only movement, existing step/border/collision checks, eight starter items,
no item drops, and strict supported-packet handling. There is no jumping, flight,
full survival simulation, extra players or arbitrary chat. World changes remain
disposable in Railway. No game/reference/Windows helper execution occurred.
