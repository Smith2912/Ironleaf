# M60 authenticated activation plan and bounded response staging

## Present seams and qualification evidence

LoginGate accepts a claimed Hello and then stays AuthenticationBlocked. There is
no authentication-success consumer. AuthEvidence, ProviderVerdict and
CheckedProviderClaim are planning/shape/correlation assertions. At M60 exact name
and UUID equality was a placeholder; [M64](M64_AUTHLIB_FACTS_RELAY.md) supersedes
it with returned UUID and requested username, without granting login authority. The
public slot/generation/attempt RequestBinding has neither private manager identity
nor one-shot consumption. The existing status Session/Stream/ConnectionManager
is not an encrypted login owner and must not acquire that authority implicitly.
An isolated completed ConfigurationExchange likewise grants no login permission.

Read-only metadata in this source executor on 2026-10-11 found Debian
libssl-dev/libssl3t64 3.5.7-1~deb13u2, pkg-config 3.5.7 and matching header version.
The planned /workspace/tooling/openssl-3.5.9 prefix is absent. This is installed
metadata, not linked or runtime-qualified evidence. The parent owns a separate
fresh reference environment; Java availability or contained offline observation
there does not establish its native provider qualification. No network permission
probe, native operation, installation or live authentication call ran here.

The Cargo graph still contains only ten original internal path crates. The prior
openssl 0.10.81 / reqwest 0.13.5 shortlist is conditional, not an approved resolved
dependency graph. Source/checksum/license/advisory, target/link/build and API
qualification must precede adding it. No software was acquired for M60.

## Native adapter sequence and security gates

1. Follow the [workspace-only acquisition plan](OPENSSL_WORKSPACE_INSTALL_PLAN.md)
   for the pinned official OpenSSL 3.5.9 source and publisher digest. Verify actual
   downloaded bytes, extraction boundaries, build inputs, headers/archive hashes,
   static linkage/dependencies and compile-time versus linked runtime version.
   Preserve system libraries; refuse fallback or vendored version substitution.
   Acquisition/setup remains a separate task; historical egress failure is not a
   claim about current permission and supplies no bypass authority.
2. In an explicitly owned native library context, qualify default-provider key
   creation/import, RSA private operations, AES-128-CFB8, digest and RNG selection.
   Query the initialized RSA operation's implicit-rejection setting and require
   enabled behavior. Context creation or a CLI version alone proves none of this.
   OpenSSL's [decryption warning](https://docs.openssl.org/3.5/man3/EVP_PKEY_decrypt/)
   distinguishes default-provider implicit rejection from other providers.
3. Resolve exact openssl 0.10.81 and its actual sys/transitive graph only after
   review. Public binding documentation offers a
   [library context](https://docs.rs/openssl/latest/openssl/lib_ctx/struct.LibCtx.html),
   but the inspected [Decrypter wrapper](https://docs.rs/openssl/latest/src/openssl/encrypt.rs.html)
   accepts a key rather than an explicit context/property selection. That surface
   alone cannot establish context-qualified RSA or expose all required provider
   queries. Exact pinned wrapper/source coverage remains a design gate; do not
   silently add local unsafe FFI or weaken workspace lint policy to bridge it.
4. Before private operations, bound public DER/key/ciphertext lengths, key
   parameters, native output buffers and operation counts. Exact release key,
   challenge and digest-input facts are still required. For admitted public input,
   complete both required decryptions without padding/secret-length/challenge
   dependent omission. Retain implicit-rejection synthetic plaintext; it never
   proves validity. Use reviewed fixed-buffer/masked length handling and
   constant-time challenge comparison, aggregate validity, and one external
   authentication refusal. Review allocations, logs, error-stack handling, service
   request eligibility, cancellation and secret destruction as part of that path.
   Uniform error text or successful timing samples alone prove no constant-time
   property. This plan is not an approved constant-time implementation.
5. Exclude RustCrypto rsa from exposed PKCS1-v1.5 private operations: the current
   [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2023-0071.html)
   still reports no patched versions. Blinding, a generic application error or
   another crate's successful tests are not substitutes for remediation.

## Cipher, compression and owner boundaries

Retain one separate incoming and outgoing
[Crypter state](https://docs.rs/openssl/latest/openssl/symm/struct.Crypter.html)
per connection, using the qualified provider path. Do not recreate a state at
packet boundaries, clone it for speculative parsing, or finalize it per packet.
Stage output ciphertext once and retain it across partial writes; never encrypt
a retry twice. Decrypt every incoming byte once before its applicable framing
step. Native/API/provider compatibility with this state ownership is a gate.

Acquire release-specific cipher and compression cutovers independently. The
receive boundary must identify the exact plaintext response-frame end including
prefix and preserve a coalesced unread tail for the new regime. Transmit ownership
must drain the old-regime negotiation before emitting new-regime output.
Compression negotiation and RX/TX switch offsets, encrypted-versus-compressed
layer ordering, read-ahead and failure/cancellation semantics require their own
facts; no familiar older-version offset is chosen here. Pure status first-frame
custody is useful infrastructure, not an established login cutover.

A future adapter-owned identity result must bind the actual private connection
owner, current nonwrapping generation/attempt, challenge/context and validated
name/UUID. Consume it once, rejecting stale, foreign, replayed, expired, canceled
or closed attempts before admission. Planning flags and trusted-host reconnect
grants cannot manufacture it. Native qualification, local challenge validation,
service verification and exact transition custody are separate prerequisites.
LoginGate remains blocked throughout M60.

## Bounded session-validation HTTP path

The historical fixed sessionserver/hasJoined candidate is superseded by the
exact Authlib10.0.77 [M64 facts](M64_AUTHLIB_FACTS_RELAY.md): verification comes
from discovery service SESSION key verify. No fixed historical URL is established.
The response contains a UUID and no name; successful identity retains the requested
username. M64 also records the dated official discovery URL and exact observed
verification origin/path. Bounded discovery/response parsing and qualified
HTTP/TLS behavior remain gates before any request.

The future qualified client must validate discovered destinations against explicit
approved official HTTPS origins and routes, with bounded encoded query values,
no caller URL, environment override, userinfo, fragment or unapproved port.
Require certificate/hostname verification, HTTPS-only use, no redirects, no
automatic retries and application proxy discovery disabled. This is a future
client policy, not permission to unset environment proxies or bypass managed
egress. If the approved route cannot satisfy it, stop at that environment gate.
The [reqwest 0.13.5 builder](https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html)
documents separate connect/read/total timeouts; reads reset their own timer, so
the outer attempt deadline must also cover processing and cancellation.

Proposed original deployment limits are 2 seconds connect, 2 seconds each read,
10 seconds total attempt, 32 headers / 8 KiB header data, 64 KiB body, 1024 body
append calls and 8 simultaneous attempts. These are finite refusal policies, not
service guarantees or release maxima. Check absolute monotonic expiry before and
after await/parse steps; do not refresh the total deadline on progress. Admit no
late result after cancellation/owner reuse. Review the selected transport's DNS,
TLS, header-parser and individual chunk allocations before claiming these limits
cover its resources. Reqwest convenience collection/json calls are not a bounded
parser path. Disable automatic decompression; reject encoded bodies until a
separately reviewed decompression limit exists. Content-Length never overrides
streaming enforcement, and conflicting headers need explicit refusal.

Resolve and inspect reqwest's actual async/TLS graph and licenses. Its candidate
rustls/AWS-LC path has separate native/provider requirements; OpenSSL RSA
qualification does not qualify HTTPS. For the prior cited rustls issue require
the [patched version range](https://rustsec.org/advisories/RUSTSEC-2026-0285.html)
as well as a fresh complete advisory review. Bound JSON bytes, nesting, tokens,
strings/properties and duplicate-key policy; require complete parse and acquired
identity rules before minting a private adapter receipt. Redact request context,
response contents and credentials from diagnostics. No credentials are inputs here.

## Implemented dependency-independent slice

SessionResponseBody owns only original byte staging. Caller limits are capped at
65536 logical bytes and 1024 append calls, including empty calls. Optional u64
declared size is checked before allocation; each append independently checks
remaining bytes/calls and reserves fallibly before copying. Append failures
discard staged allocation and permanently refuse the owner. No partial-byte
accessor exists. Consuming finish returns owned bytes only after any declaration
matches the actual length. Debug is redacted.

This removes an unbounded body-collection gap for a future adapter. It supplies
neither actual HTTP EOF, deadlines, headers/status validation, JSON validity,
identity/correlation, secret-erasure assurance nor an activation result. The cap
does not bound library chunk allocations or allocator overhead. Detailed internal
body errors must not become padding/length/challenge-specific peer diagnostics.
Allocation failure is handled in source and reviewed, not fault-injected by tests.
Five original focused bodies cover exact and one-over byte/call quotas, counting
empty chunks, both hard endpoints, absent/zero/deceptive/oversized/u64-max declared
sizes, exact versus short/overlong completion, terminal refusal and redaction.
Rust/Cargo 1.99 formatting, locked offline all-target check, no-run linking and
warnings-denied Clippy passed. All636 original tests passed across104 nonempty
binaries, zero failures or ignored. Compiler jobs were capped at two with
incremental compilation disabled; serial tests used a fresh owned TMPDIR and
2 GiB virtual-memory, 128 MiB file and 256 open-file limits. Timeouts were60s
format,180s check/Clippy/test and240s no-run linking, each with5s kill grace.
The test-owned root was empty after cleanup. Logs are
/tmp/ironleaf-{fmt,check,link,clippy,tests}-m60.log. Complete nine-path four-team
review precedes normal private-branch publication and exact remote verification.
These executed tests exercise only original contracts; no native or HTTP runtime
was validated. Proprietary scope and historical notices remain
unchanged; no dependency, lockfile, main/review/default branch or Railway change.

## Execution inventory and next handoff

| Piece | Local evidence / next gate |
| --- | --- |
| Original response collector, claim/correlation checks and blocked LoginGate | Compiled and exercised by the original offline suite. No provider or session identity follows. |
| OpenSSL native input | Local Debian3.5.7 metadata only. Fresh environment must supply exact3.5.9 acquisition/build/link/runtime/provider/implicit-rejection qualification under the reviewed plan. |
| Optional RSA/cipher binding adapter | Not resolved, compiled or run. Native qualification, pinned dependency/advisory/license review and context/query API coverage must precede implementation. Native tests do not qualify application rejection composition. |
| Session HTTPS and complete response parser | Not implemented or run. Approved async/TLS/transport graph, actual service facts, bounded parser/header/chunk/deadline/cancellation and owner identity rules remain gates. Body staging is ready for that future consumer. |
| Cipher/compression activation | No live owner or cutover implemented. Exact release offsets/layer order, private one-shot identity custody and negative partial-write/coalesced-tail/cancel/replay tests remain necessary. |

The parent's fresh worker and any separately authorized native executor should
return exact artifacts/hashes/provider settings and finite release facts; this
source executor supplies no substitute crypto provider or guessed service schema.
Live account/session calls and authenticated client acceptance require their own
explicit execution handoff after those gates. Join fields and registry contents
are independent unresolved inputs and were not used by M60.
