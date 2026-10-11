# M71 isolated cutover deadline custody

Parent accepted M70 commit c020dd2d9f5ab3b563bf230c5cf28614866e0b6c and
initiated separate qualification at that immutable revision. Its final review
conditionally clears existing finite offline smoke tests; no new execution result
was relayed. M69's native smoke receipt remains scoped to its old commit.

M71 changes only the isolated cipher-cutover candidate plus this handoff. A
host-supplied absolute Instant deadline must be future and at most ten seconds
from owner construction. It never refreshes. Mutable entry boundaries observe
expiry, clear bounded Rust buffers and drop backend/both directions. Output,
plaintext and native hash views now return Result and refuse expired access.
Immutable access does not destroy custody; explicit polling/mutable access/drop
is required for cleanup. No exported borrow/copy has lasting freshness authority.
Closed views now signal Closed rather than an empty slice.

Deadline checks also precede paired response and refusal encryption after encoding,
surround each inbound segment and precede publication of successful staged data.
These are cooperative clock checks, not preemption or an atomic promise that time
cannot cross between a check and a native call. Native login construction precedes
the owner, and is not bounded by its deadline. The host must supervise scheduling,
write cancellation and native worker resources separately. No timer, whole-attempt
interrupt, optimizer-resistant erasure or qualified native cleanup is claimed.

Eight original mock bodies include all six prior custody tests and two new deadline
fixtures. They cover invalid construction and private pre-existing expiry at four
phases across six mutable boundaries, checking no additional response/decrypt calls, cleared
buffers, dropped owners and absorbing closure. The mock counts response/decrypt
calls; absence of expired refusal encryption is established by source review,
not an encryption call counter. They do not inject deadline crossing
inside a transform; those post-transform guards remain source-review evidence.
The bounded pipeline passed default format, locked offline all-target check,
Rust no-run linking, warnings-denied Clippy and eight mock tests (zero failed or
ignored). Native-feature cutover library AND test source passed metadata-only
Clippy with declared MSRV1.85 lint context on actual Rust1.99.0. The unchanged
native library metadata was rebuilt as input. No foreign linking/execution or
actual MSRV compiler test occurred. Jobs2/incremental0, format60s/checks180s/
metadata60s with5s kill grace; serial tests used an owned empty-afterward TMP root
and2GiB virtual-address/128MiB file/256-descriptor bounds. Logs are
/tmp/ironleaf-cutover-{fmt,check,link,clippy,tests}-m71.log and
/tmp/ironleaf-cutover-native-{library,test}-metadata-m71.log, with root paths
recorded in /tmp/ironleaf-m71-checks-root.txt and
/tmp/ironleaf-cutover-tests-root-m71.txt. The initial metadata command used an
invalid artifact filename; correcting it to the required lib-prefixed name
resolved the tool invocation failure. No source/lint weakening was needed.

## Resolved finite facts and actual remaining gates

Parent reconfirmed bundled Authlib GET from bytecode. The server digest is
SHA1(server ID in ISO8859-1, shared secret, exact encoded public key), rendered as
signed two's-complement lowercase hex. The observed contained26.3 request uses
empty server ID, authentication true and162-byte RSA1024/e65537 SPKI with NULL
parameters. LoginSuccess's extra UUID is the listener session UUID, lazily
generated/reused while connections are active and reset when empty, not the
identity UUID. Cipher installation follows KEY before the auth thread; inbound
decryption includes the outer prefix before frame splitting; outbound framing
precedes encryption. These parent-relayed facts are not new local observations or
client-acceptance evidence. Do not reopen them as unresolved research questions.
Non-null PropertyMap and nonempty ProfileAction JSON structures/semantics remain
the genuine behavior dependency; the strict null/empty parser policy is unchanged.

M70's native fixture still lacks independent DER parsing/re-encoding/key-parameter
equality and full signed digest comparison for a synthetic16-byte secret plus the
exact sent DER. Its abc vector and hash-text length do not establish that binding.
Receiver work also needs actual native coalesced-tail crossing4096, fragmented
continuation, zero/partial request/refusal writes, backpressure, failure paths
without partial publication and reviewed test-only ERR inspection/injection.
Unsafe test helpers must remain private/test-only and independently reviewed.

Service deadline checks around awaits prevent a late receipt, but M70 does not
propagate the shorter overall deadline into the transport's separate ten-second
request timeout. In-flight work can outlive the overall deadline. This is an actual
boundedness gap, not prompt cancellation. The next bounded service revision must
propagate that same absolute budget into each transport request/body lifetime and
receive qualified short-deadline loopback evidence. Even then, underlying started
DNS/NSS work and cooperative cancellation require their own lifetime policy.
Header checks occur after library allocation. Reusable native startup, constructor
fault cleanup, RNG/mapped code, optimized timing/oracle composition and secret
destruction remain gates. Future admission must consume evidence from the same
private crypto/connection attempt, never promote service strings to authority.

Production graph/lints, main and Railway remain unchanged. Network admission is
closed. No Java/Mojang readiness or status-matrix task blocks this source role.
