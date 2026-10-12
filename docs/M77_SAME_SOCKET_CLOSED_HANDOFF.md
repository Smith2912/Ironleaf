# M77 same-socket introduction and private encrypted continuation

This checkpoint closes the source gaps with EXISTING original codecs/state/model,
without public admission, production listener, backend or deployment changes.
No actual TCP/native/TLS/HTTP/reference/game/container execution occurs here.
All parent receipts retain their immutable pins; none qualifies this new feature.

## Source connection and authority contract

PendingSocketLogin consumes one fresh accepted TcpStream, NativeLogin, immutable
budget and cancellation. No caller name is accepted. Private Prelude interprets
exactly canonical protocol777 LOGIN2 handshake and Login Hello from that socket;
nonempty requested name<=16UTF16/48UTF8 is copied privately, claimed UUID discarded.
The8192-byte buffer retains raw bytes after Hello (KEY and encrypted tail), with
no premature framing/decryption. Malformed/version/selector/capacity errors close.
Every split/coalescing boundary is covered by original parser fixtures.

into_auth transfers SAME socket/key/challenge/deadline/cancellation once and feeds
untouched raw tail into NativeCutover without processing it before actual request
drain. No public stream+name constructor, reconnect, socket/key extraction or feed/
write-count assertion remains. Pending drop disarms only after successful transfer;
all other failure/drop paths close/cancel. Existing ambient FD aliases cannot be
ruled out: host must accept then move, never clone/inherit/retain another descriptor.

Private cfg(test,native-http) run_closed obtains actual sealed candidate from that
owner, retains Evidence itself (socket/cipher/service/lifecycle/budget borrows), and
encodes Finished only from its checked profile. No copied UUID/hash/receipt is used
to create new authority. The[0x77;16] extra session nonce is explicit synthetic
fixture policy, NOT service UUID or production randomness/session policy.
Fresh config/bootstrap preflight occurs before service or Finished output.

One bounded diagnostic segment<=4096 uses the SAME existing native pair. The
cutover seam does not expose handles/keys/reset/identity; the existing NativeDuplex
already exposes bounded raw outgoing staging. PendingWrite retains exact plaintext
correspondence with that staged ciphertext. OS partial counts consume only matching
prefixes; pending/partial does not encrypt again. Budget checks surround operations.
Only actual read EOF survives as private SocketEof; all other faults stay failures,
clear buffers logically and close both socket/cipher. Optimizer-proof erasure is
not claimed. EOF during suspended service/result/plaintext custody remains deferred.

After actual Finished drain, exact canonical ACK01 03 with no residue is required.
The SAME evidence-owned encrypted transport enters existing DiagnosticConnection,
which handles actual config counts/Finish ACK, sixteen bootstrap frames, loading/
teleport controls and model actions. No self-reference/second pair/socket reopen or
public admission conversion exists. Normal builds have no successful continuation;
AdmissionCandidate remains QualificationIncomplete and production LoginGate closed.

## Supported private fixture entry and exact limits

The supported product unit entry is handoff::receiver::actual_closed_loopback_pipeline,
compiled ONLY in the library's test build with native-http, ignored by default.
It uses public PendingSocketLogin/owner APIs and the reviewed private continuation;
it never includes source externally, fabricates Evidence fields or rewrites private
APIs. Receiver must compile it against the qualified prefix before any execution.
Future command (NOT run here), in a fresh serial independently contained worker:

```sh
cargo test --manifest-path scratch/auth-admission-candidate/Cargo.toml \
  --features native-http --offline --locked --lib \
  handoff::receiver::actual_closed_loopback_pipeline \
  -- --ignored --exact --test-threads=1
```

Set IRONLEAF_M77_CLOSED_FIXTURE=qualified-receiver before exec: this is explicit
intent only, not a containment certificate. The entry starts a10s absolute deadline
BEFORE environment/files/builders/native initialization, binds127.0.0.1:25477 only,
accepts ONE socket then drops listener, uses current-thread Tokio, and runs finite
4096-iteration/1ms accept/introduction/KEY/config-model loops under original budget.
No automatic listener/entry executes in default tests or production imports.

The original fixture contains empty-pack/all-value ONE fictional registry plus
M68 bootstrap/model, not actual one-core-pack client compatibility. It requires
batch/loading/teleport gates, position[8.5,1,8] and at least two accepted model actions
(including teleport/movement), schedules health and observes actual EOF after output
polling. It does NOT assert placement/breaking, persistence or Minecraft acceptance.
Synthetic peer must independently decrypt/parse every frame and decide when to close.

Private conservative outbound reservation precedes native construction: staged
bootstrap payload+170 framing allowance+1024 configuration+4096 Finished+16*4096
model reserve must be<=256KiB; ceil(framed bootstrap/4096)+16+1+2+1+16 updates must
be<=64. Checked overflow/boundary negatives are pure tests. This is fixture-specific,
not a general budget framework. Inbound KEY-tail/segmentation still consumes existing
native64-update/256KiB direction quota and fails closed. No quota reset or extension.
Diagnostic2MiB cap does not override native limits. Entire auth/config/model remains
within the original10s budget; no longer-lived post-auth transition is implemented.

## Fixed-host TLS topology and necessary startup checks

Three separate mount/PID views: worker with CA PUBLIC PEM only; TLS fixture with its
private test key; synthetic client with public request DER/its own synthetic secret.
They may share ONLY an isolated network-none namespace, no published ports/external
route. Never place server private key in a worker-visible bind, filesystem or PID
view. Dedicated outer observer owns exact processes/container/resource domains and
survives controller death. No worker Docker socket, privileged mode, cap additions,
host namespaces, sysctl/security changes or credentials. Existing normal443 binding
must already work; do not rewrite ports/URLs or relax privileges to force it.

Before process/provider/CLIENT initialization mount readonly /etc/hosts entries:

```text
127.0.0.1 discovery.minecraftservices.com
127.0.0.1 sessionserver.mojang.com
```

HTTPS server listens127.0.0.1:443, cert exact DNS SANs/serverAuth/valid time/fixture CA
chain; normal Host/SNI/certificate/hostname checks remain. Worker environment has
SSL_CERT_FILE=/fixture/ca.pem and SSL_CERT_DIR=/fixture/empty-certs (empty directory),
with no inherited proxy/credential or unqualified loader policy. Native3.5.9 loader
configuration and mapped hashes must be explicitly receiver-qualified.

The ignored entry REFUSES before native/HTTP if CA paths differ, public PEM regular/
nonempty/readable<=64KiB/certificate markers fail or PRIVATE KEY appears, certdir is
nonempty, or hosts file regular/nonempty<=4096 has missing/duplicate/nonloopback/
malformed fixed-host rows or invalid UTF8. Reads have128-attempt and byte sentinels
plus deadline checks. Those necessary checks do NOT prove readonly mounts, route/
NSS behavior, private-key PID separation or aggregate cleanup; metadata/open/read/
dir can block, so external watchdog remains required. Local locked reqwest0.13.5→
platform-verifier0.7.1→native-certs0.8.4 source supports pre-init SSL_CERT_FILE/DIR
loading, not a new runtime trust receipt. No public URL/resolve/root-client seam.

Serve only GET discovery host /minecraft/client without query, then GET session
host /session/minecraft/hasJoined with exact username=Fixture77 and independently
derived serverId (optional ip absent). Use existing original discovery fixture
selecting the exact fixed URI; synthetic profile UUID/name/properties/actions only,
no real account. Bound Content-Length/JSON, no compression/redirect/retry/proxy.
Fixture independently validates actual request DER+secret digest and query encoding;
asserted fixture UUID/hash cannot manufacture Evidence. Each certificate-failure
case uses a fresh worker/root state; reject wrong SAN/unknown CA with zero HTTP body
requests. No live service substitutes for the closed fixture.

## Finite reviewed matrix to implement/qualify before execution

Maximum18 new keys: six socket cases + twelve TLS cases, fresh serial one-key workers.
Three separate plain diagnostic TCP cases use zero keys and no auth evidence.
One successful ignored entry is implemented; the complete external client/TLS case
controller and remaining negative fixture drivers still require code/review. No
case in this matrix has run on M77.

Socket six: no KEY→budget refusal; valid fragmented KEY plus raw4096 encrypted tail/
backpressure/fixed refusal; malformed KEY→terminal no cipher; rejected pair→terminal;
EOF before cipher; EOF after cipher. Synthetic peer independently decodes Hello
DER/challenge, encrypts synthetic KEY using reviewed original public RSA helper,
maintains its own CFB8 offsets and parses fully framed encrypted refusal. Wrong
protocol/Hello/claims are also covered by pure parser negatives, not TCP evidence.

TLS twelve: valid blocked result/drop; cancellation; absolute deadline; post-begin
future drop; name mismatch; invalid UUID; malformed body; wrong SAN; unknown CA;
redirect refusal; EOF during await; EOF with held result. Last two must REPORT
DEFERRED detection and eventual close/drop rather than infer alive-peer proof.
Use exact fixed method/Host/SNI/path/query and separated private test key. Verify
whole retained body permits/cancellation/one-shot custody and cleanup before release.

Diagnostic TCP three: config ACK→sixteen frames→batch/loading/teleport→movement/health;
early ACK under varied segmentation (EarlyInput policy is intentionally segmentation-
sensitive diagnostic policy); EOF while output is pending. These are explicitly
unauthenticated diagnostics, distinct from the supported encrypted success entry.
The encrypted coherent success path additionally traverses actual service evidence,
Finished ACK and SAME cipher config/bootstrap, under the fixed fixture reservation.

Every case has finite body/request/connection/action caps and original deadline,
independent outer12s termination trigger and separately bounded observed kill/reap/
empty-domain/removal handling. Trigger is not completed12s lifetime proof. Receiver
must declare actual cleanup guard and whole-matrix bound BEFORE starting; failure/
unknown kill/reap/ownership holds capacity and refuses new work. Record source/image/
loader/library hashes, native startup/first-call maps, TLS roots/leaf hashes, exact
process ownership, actual transforms/bytes, encrypted peer transcript and final
resource emptiness. Do not record private keys/secrets/account data. Retain failures.

## Local evidence and remaining gates

Rust/Cargo1.99.0, two compiler jobs, incremental0, finite owned target roots: default
auth fmt/offline locked check/Rust no-run linking/Clippy and26 pure tests plus one
private-construction compile-fail doc; default cutover13 mocks with equivalent
checks passed. Defaults do NOT compile/run native HTTP, new pending socket wrapper,
private encrypted continuation or ignored TCP entry. No foreign link/calls occurred.
All161 registry blocks remain byte-identical to M76; lock177 packages adds six
original internal fixture crates/edges and already-locked Tokio1.53.2 features.
Production ten-crate graph/main/Railway unchanged. No install/security/backend change.

Need exact new-pin combined feature/type/link/borrow/!Send/!Sync/Clippy and independent
fixture review BEFORE execution. Private unit entry remains ignored/unqualified.
Real fixed-host TLS trust/routing, native mappings/interposition/RNG/ERR/oracle/fault
cleanup, descriptor exclusivity, EOF observation and whole-worker containment require
runtime evidence. Target Railway capabilities remain unverified due access gap;
ordinary children are not proof of hostile-descendant isolation. No nested Docker or
bwrap weakening chosen. Pending PC read-only inspection permission belongs to parent.

For a later genuine client playtest, implement real core-pack/omitted-value/Finish
transcript, compression policy, production session nonce/lifetime transition and
qualified admitted SAMEconnection dispatch; private fixture success grants none.
No supported playable date or full client compatibility follows from this milestone.
