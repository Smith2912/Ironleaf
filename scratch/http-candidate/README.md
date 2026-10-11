# Original HTTP transport candidate source handoff

This isolated library is source for the parent's bounded receiver qualification,
not a production adapter or a completed HTTP/JSON identity implementation. It has
no executable, service invocation, production dependency edge or LoginGate
consumer. No compile, native linking, HTTP request or runtime test of this new
transport source ran in the source executor. The parent's previously reported
graph/API feasibility checks do not qualify these new source files.

## Exact source and lock custody

Files: Cargo.toml, Cargo.lock, src/lib.rs, src/transport.rs,
src/auth_destination.rs and src/session_response_body.rs. SHA256SUMS identifies
the exact transferred bytes. Four transport/library fixture bodies are original
new work, unexecuted here; receiver execution must use --test-threads=1 because
one fixture exercises the process-wide permit pool.
Destination and body modules are byte-identical copies of original production
modules at M65 5640875af849df505e2c3f50c3d7945b2a12aa96, respectively SHA256
9aa603c3ff0ca7bdedbfa3c52b758eceb1144c9ba1a9368559993c9f1d1b98ba and
888c0913d111533a7f762ba1573c6ce8abc0b70a8ad2610331cec2d22860e2e3.
No third-party implementation, reference body, JAR, account data or secret is
included. Dependency source remains external, subject to its original notices.

Cargo.lock is the exact prior reviewed crypto scratch lock from
/tmp/ironleaf-m60-offline.AEQxqH/crypto/Cargo.lock: 39288 bytes,162 packages total,
161 registry packages, SHA256
488cbed2d3e402dc96724c74f63edbd77951d62c625745e7fc74c46c8f1a7c0e.
The package identity and dependency/feature declarations are unchanged:
openssl=0.10.81, reqwest=0.13.5/default-features=false/features rustls+query,
rustls>=0.23.45,<0.24 (locked0.23.45). An empty [workspace] stanza isolates this
scratch from the ten-crate production workspace; local unsafe/Clippy policy
stanzas add no dependency. No lock regeneration or resolution occurred.

The old /tmp/ironleaf-m60-offline.AEQxqH/http scratch is different:155 registry
packages and lock SHA256
715f9b0cb3f158ccebad99c84e8023d196fc4eeb34fbd4fd8a32baf6d3bb9118.
Its resolver.rs/custody.rs are helpers, not a real HTTP or JSON adapter. They are
not substituted for this source or the exact reviewed161-package lock.

## Implemented candidate surface

One process-wide client configuration selects HTTPS, HTTP1, no application proxy,
redirect, retry or decompression, default certificate/hostname checks,10-second
request timeout and2-second connect/read timeouts. No public caller URL, method
or client override exists. Fixed discovery route and exact pure verification
selector/form-query helpers constrain construction. GET is an original candidate
choice pending the exact verification method fact; it is not an Authlib claim.
Pure selector checks of caller strings do not authenticate a discovery document
or establish its JSON hierarchy. No arbitrary discovery URL is consumed.

Normalized headers are checked after library parsing/allocation: status200 only,
at most32 headers/8192 combined name/value bytes, no Content-Encoding or
Transfer-Encoding, at most one canonical decimal Content-Length<=65536.
The logical collector caps65536 bytes and1024 append calls including empty ones,
checks declared length at real response completion and releases no partial body.
Library chunk/header/TLS/native/NSS allocations are not thereby bounded.

Eight process-wide permits cover active futures and returned bodies. Returned
body ownership retains the permit until drop, even when stale. Monotonic10-second
checks surround awaits and precede each exposed body borrow; cancellation is a
cooperative flag and does not wake an await. Callers may drop futures. Neither
drop nor expiry proves detached DNS/native work stopped. Query staging is bounded
per call but precedes permit acquisition. A borrow-time check
does not cover arbitrary subsequent caller parsing; no JSON consumer is present.
Errors and Debug output redact response/query contents; discarded allocations
are not guaranteed secret erasure. The client is initialized once, with sticky
failure; receiver runtime/roots/process initialization must be qualified.

## Remaining exact gates and receiver scope

Missing finite facts: verification HTTP method, discovery environment/product/
service/endpoint JSON hierarchy, and complete UUID/property/action element schema
and recognized error mapping. There is no identity JSON parser, identity verdict,
account/attempt binding or production deadline/cancellation consumer here. Any
body remains untrusted. Authenticated network admission stays closed.

Default resolver behavior still needs retained lifetime containment for actual
blocking DNS work, address limits and OS/native resource envelopes. Normalized
headers cannot prove pre-normalization raw framing/duplicates. TLS trust inputs,
linked provider/native graph, request deadline behavior, cancellation, actual
transport framing and application oracle resistance require receiver evidence.

The unchanged graph includes OpenSSL even though this library makes no OpenSSL
calls. The receiver must use the separately approved exact native environment;
this source executor has system3.5.7 and did not use it as a fallback. Preserve
the lock, verify all161 registry checksums against the prior review, build locked
offline with at most two compiler jobs/incremental off and owned bounded output,
and distinguish compilation from runtime results. There is no launch script or
automatic request. Network/account/reference/client execution requires the
parent's exact handoff; this artifact does not supply it. Preserve managed egress
policy and do not introduce alternate routes during qualification.
