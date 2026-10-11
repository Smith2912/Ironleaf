# Isolated HTTP transport candidate: M72 deadline supervision

Original standalone library, no executable, automatic request, production consumer
or identity grant. Admission remains closed. M72 changes this source/graph; old
M66/M70 receipts stay attached to immutable old bytes. This worker has not compiled,
linked or run the HTTP graph/four fixtures. Separate budget/default-service evidence
and receiver scope are in [M72 handoff](../../docs/M72_SERVICE_DEADLINE_HANDOFF.md).

Both discovery_candidate and verification_candidate now require a borrowed
AttemptBudget, reexported with Cancellation from the new original path package.
The service supplies the same absolute Instant deadline/shared cancellation to
both routes. A budget admits a future deadline at most ten seconds from construction;
requests/chunks/clones/body access never refresh it. Each request builder receives
only remaining() as its timeout. Every send/chunk-read future is owned by supervise,
which polls a registered watch cancellation and Tokio sleep at the absolute deadline,
with priority checks before work and before publishing a ready output. Admitted
supervision requires a Tokio runtime with its time driver enabled.

Expiry/cancellation wake pending supervision even when work never wakes. This
supervises Rust future custody, not synchronous work inside a poll or started
blocking DNS/NSS/native activity. Scheduling can delay observation: no unconditional
wall-time, physical abort or resolver-termination guarantee follows. Returning or
dropping supervision drops owned work; this helper spawns no tasks/threads. Cancel
is monotonic and persistent, waking all registered subscribers. Actual send/read/
drop/timeout/cancellation behavior remains qualified loopback work.

UntrustedBody clones the exact budget and retains its permit until drop. as_bytes
rechecks original deadline/cancellation. Stale retained bodies have no automatic
destruction timer and still hold permits. Escaped borrows/copies convey no lasting
freshness or authentication. Four HTTP fixtures remain unrun here; retained-permit
fixture measures cancellation/drop, while live body expiry requires receiver tests.
Seven independent original budget fixtures test timer/wake/drop without HTTP.

Preserved policy: fixed HTTPS discovery/exact verification routes, parent-confirmed
GET, no public URL/method/client override. Shared client uses HTTP1, default TLS
certificate/hostname checks, no application proxy/redirect/retry/decompression,
maximum ten-second library timeout/two-second connect/read limits; remaining request
timeouts narrow that policy. Eight process-wide permits cover futures/held bodies,
not total resolver/process/RSS resources. Query staging is bounded before permits.

Status200/expected URL are required. Normalized headers are checked after library
allocation:32 values/8192 combined bytes, no content/transfer encoding, canonical
single content-length<=65536. Collector caps65536 bytes/1024 append calls (including
empty), checks declared completion, exports no partial body. TLS/native/header/chunk
allocations remain separate gates. Errors/Debug redact query/body content; discarded
memory is not guaranteed erased.

All161 prior registry package blocks remain byte-identical, including versions and
checksums. Existing openssl0.10.81, reqwest0.13.5 (rustls/query/no defaults) and
rustls0.23.45 remain pinned. One new original attempt-budget-candidate path edge
uses already locked Tokio1.53.2. HTTP lock now has163 packages (161 registry/two
original paths). Budget's separate three-package graph contains Tokio/pin-project-lite
with the same prior source/version/checksum identities and pruned dependencies.
No new registry version or implementation is vendored. Destination/body helpers
remain exact original M65 bytes. SHA256SUMS inventories all source inputs.

OpenSSL remains in the HTTP graph despite no OpenSSL calls in this library. This
worker never substitutes system3.5.7 for qualified3.5.9. HTTP feature compile/link,
Clippy/doctests and loopback execution belong to the qualified receiver. Production
graph/lints remain unchanged. Remaining Gson/property edge cases/downstream action handling, DNS/NSS lifetime, pre-allocation
header containment and same-private-attempt authentication/admission are independent
gates. This handoff implies no live account/service/reference permission; parent
retains environment and execution control.
