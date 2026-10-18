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
allocation:32 values/8192 combined bytes, no Content-Encoding, canonical single
Content-Length<=65536. The Oct18 framing repair additionally accepts exactly one
Transfer-Encoding: chunked token (case-insensitive, optional SP/HTAB padding), only
without any Content-Length. Duplicate/listed/additional/unknown transfer codings
and conflicting lengths still refuse. Reqwest/Hyper decodes HTTP/1.1 chunk framing
before Response::chunk; this is not compression support or identity evidence.
Collector caps65536 bytes/1024 append calls (including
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


The source-only actual auth path now has a fresh per-attempt `AuthAttemptTransport`:
exactly one discovery then one verification, immutable original budget, no clone or
client/URL extraction, and the same builder policy as existing shared diagnostics.
Every operation burns its stage before await; failed or dropped operations cannot
retry or produce completion. Only two successful actual fixed GETs passing status,
URL and head validation plus complete EOF collection produce nonclone opaque
`CompletedAuthRequests`. Consuming this token can move the original cancellation
into a caller-predeclared bounded whole budget; the token grants no identity or
host cleanup authority. Shared diagnostic APIs cannot produce it.

Pinned dependency source contract: reqwest0.13.5 DNS/gai.rs22-30 delegates to
hyper-util0.1.21 connect/dns.rs117-148, awaiting the blocking GAI job before returning
addresses. connect/http.rs559-577 collects that entire list before TCP;
731-755/978-1007 race IPv4/IPv6 inline TCP futures, not extra DNS jobs. Pool max
idle0 disables the pool (legacy/pool.rs114-139); legacy/client.rs391-400 bypasses
background connection races. HTTP/1 dispatchers still spawn at client.rs569-596
and TokioExecutor discards joins at rt/tokio.rs117-127. Full EOF is not dispatcher
termination or native NSS/global cleanup. Tokio1.53.2 task/blocking.rs106-120 makes
started GAI abort ineffective; cancellation/drop/timeout yields no completion and
requires final qualified worker cleanup. Residual dispatchers stay charged to the
same worker until final cleanup; no cleanup boolean or new resolver/backend exists.
These are local pinned-source facts, not new runtime/host qualification receipts.


The deployed verification-http/response-head error exposed an overly broad policy:
all Transfer-Encoding, including standard chunked framing, had been rejected.
The pre-fix positive regression failed Head. New fixtures exercise actual locked
Reqwest0.13.5/Hyper1.12.0 on bounded private loopback HTTP, through the same fetch/
collector: valid chunked data succeeds; malformed chunks, missing terminators,
truncation, oversized decoded bodies and TE+Content-Length refuse. The test client
is cfg(test)-private and adds no production HTTPS/URL override; it verifies framing,
not TLS or authenticated profile custody. Tokio1.53.2 is an existing pinned runtime
added only as a direct dev dependency; registry package/version inventory is unchanged.

HTTP/1.1 framing facts: https://www.rfc-editor.org/rfc/rfc9112.html#section-7.1
and ambiguity refusal: https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3 .
No specification or dependency implementation code was copied into the host.
New fixed error labels distinguish response-content-encoding, response-transfer-
encoding and response-framing-conflict; they expose no values/URLs/queries/bodies.
The live log did not preserve its offending header, so this fixes a reproduced
compatibility defect while actual hosted join remains a separate runtime check.
