# Private same-socket composition and closed fixture (M78 WIP)

Original isolated library, unsafe forbidden, four security Clippy denies and
publication disabled. Production has no dependency/startup edge to this package.
AdmissionCandidate remains ALWAYS QualificationIncomplete. Default Evidence is
privately uninhabited; no mocked crypto/service/receipt/UUID/hash factory can create
public admission. No public configuration/Success continuation or listener exists.

Under native-http, PendingSocketLogin::new consumes TcpStream, actual NativeLogin,
absolute deadline, cancellation and a reference to ListenerSessionOwner, with NO caller name. Its only introduction
input comes from that same private nonblocking socket. It parses canonical bounded
protocol777 LOGIN2 handshake then Login Hello, copies a nonempty name<=16UTF16 units/
48UTF8 bytes, discards the claimed UUID as identity evidence, and retains every
following byte raw (KEY framing/coalesced encrypted tail included). It parses at
most those two frames per call in an8192-byte buffer. Malformed/version/selector/
capacity faults clear/close; fragmented input remains pending. The ready metadata
is private and cannot be constructed through public APIs.

Consuming into_auth transfers the SAME socket/key/challenge/deadline/cancellation
once, feeds untouched raw tail into NativeCutover, and disarms pending-owner cleanup
only after successful transfer. It neither processes KEY before actual request drain
nor resets budgets. The old public stream+name ConnectionAdmissionOwner constructor
is removed. No Clone/getter/extraction/replacement/reconnect/raw byte feed or caller
write-count method exists. Native key generation precedes Pending construction:
external supervision must begin before it. Prior socket aliases/inherited descriptors
cannot be detected by Rust ownership; fresh accept/move without clone is a premise.

poll_io invokes the private shared syscall-custody core, at most one4096-byte write
and read. Exact successful OS counts alone advance output. Pending/interrupted
retain ciphertext; EOF/zero write/fault/invalid count/budget/crypto failure closes
socket and cipher. KEY processes once after actual plaintext request drain; raw
tail and later input retain native offsets. Pending plaintext blocks reads; refusal
only drains already-encrypted Disconnect. Counts prove local acceptance, not peer
receipt. Deadline checks are cooperative and cannot preempt syscalls/native calls.

Only the owner's actual pair yields its private digest for its own sealed service
request with same-socket derived name. First admitted poll burns the attempt before
await. Actual Evidence holds socket/cipher/service/lifecycle/budget and getters
recheck correspondence; after-begin error/future drop/result discard/owner drop
cancel and close all. The suspended service future/result prevents concurrent IO,
so EOF detection during await/result/plaintext custody remains deferred. Copied
UUID/hash/name/SocketStep metadata is never authority. No public mock can substitute.

PRIVATE cfg(test,native-http) handoff obtains actual sealed evidence internally,
retains it throughout the same encrypted adapter, frames Login Finished from that
profile, drains matching ciphertext using actual syscall counts and requires exact
canonical ACK01 03 without residue. It then owns the existing DiagnosticConnection
configuration/bootstrap/model on that SAME socket/pair. Partial output retains exact
plaintext↔ciphertext correspondence; there is no second pair, re-encryption on
Pending/partial writes, key export, copied receipt or arbitrary socket setter.
Finished uses the checked listener lease nonce. First demand occurs after Hello,
before KEY can drop the existing NativeLogin backend, using that context’s checked
RNG. The listener cache is reused while physical leases live and reset on last
release. It is distinct from service UUID and confers no identity authority. Fresh configuration/bootstrap
preflight occurs before HTTP/Finished. Only private read EOF has a preserved EOF
classification; other faults cannot be counted as successful closure.

The supported M78 native unit entry is ignored, loopback-only and requires explicit
receiver intent, exact fixture hosts/CA controls, fresh single-key process, independent
watchdog and reviewed external client/TLS peers. It remains UNCOMPILED/UNRUN here at
native-http. Normal builds expose neither that entry nor a successful admission
transition. Its original10s deadline starts before native initialization and remains
unchanged through auth/config/model; there is NO longer-lived play transition.
Conservative outbound fixture reservation must fit existing native64-update/256KiB
quotas. Inbound segmentation/quota failures still refuse; no counters reset and no
unrestricted gameplay or Minecraft client compatibility is asserted.

Default evidence:38 original tests (the prior26 plus eight listener custody and
four finite policy bodies) and one
private-construction compile-fail document. None opens TCP or runs native/TLS/HTTP.
The cutover package separately has13 mock bodies. Defaults pass fmt/offline check/
Rust no-run linking/Clippy; combined feature/new pending/actual continuation/ignored
entry require qualified receiver type/link/borrow/runtime checks at the NEW pin.
Dependency lock has177 packages; all161 registry blocks remain byte-identical to
M76, with only original internal fixture paths and already-locked Tokio1.53.2 added.

Required containment policy remains externally supervised work with12s termination
trigger, native budget<=10s, whole-domain kill/awaited reap/verified emptiness before
capacity release. Trigger is not a completed lifetime guarantee. No backend, bwrap,
security, network or Railway setting changed. Exact supported test command, finite
closed-loopback matrix and remaining client/runtime gates are in
[M78 migration handoff](../../docs/M78_SOURCE_MIGRATION_HANDOFF.md).

The core-pack configuration path now uses the existing fixed one-pack preview:
exact same-owner minecraft/core/26.3 echo,33 omitted-data registry/tag frames,
separately drained Finish, then Finish ACK. The supported fixture explicitly uses
NoCompression. No external listener or production actor admission is enabled.

policy.rs is compiled ONLY for tests: original immutable auth deadline<=10s,
predeclared whole deadline<=30s,16 actions, direction/stage/shutdown reservations
and64-update/256KiB cumulative planning. AuthCleanup is uninhabited. This is WIP,
not an implemented auth-to-play transition. M79 adds concrete consuming Rust
response-body/permit release and retains the sealed profile, same socket/pair,
original auth deadline and cancellation in Evidence. Resolver/helper-domain reap
and a reviewed post-auth lifetime contract remain absent. The test-only planning
ledger does not enforce native counters. No expired Evidence is promoted.

`PendingSocketLogin::new_with_plan` installs a noncloneable cutover SessionPlan
before KEY or any cipher use. That separate actual path enforces auth/shutdown
stage reservations against the same native pair's cumulative attempted usage,
including failed attempts; bootstrap/play credit stays inaccessible. The legacy
constructor and ignored receiver remain10s diagnostic paths without this staged
plan. No action-limit or longer whole-session transition is enabled. M79 combined
native-http all-target check, no-run linking and Clippy passed against the installed
explicit OpenSSL3.5.9 prefix; actual native/TCP/TLS runtime checks remain UNRUN.
See [M79 source evidence](../../docs/M79_SOURCE_POLICY_AND_LOCAL_RELEASE.md).

The host must create and retain exactly one ListenerSessionOwner per actual
listener; the facade itself does not prove that association or process-wide
capacity. It owns up to four noncloneable physical leases per facade, using
checked generations and terminal quarantine on uncertain release. The native
worker’s existing one-key construction restriction remains unchanged.

Current M80 supersedes the transition gaps above: approved success-only completed
request custody now permits a consuming actual bounded-session path. It does not
claim all helpers/threads reaped. ConnectionAdmissionOwner::obtain_bounded_session
moves Evidence and its sealed profile, same socket, cipher pair, cancellation and
listener lease into distinct BoundedSessionOwner. The original preinstalled plan
supplies whole expiry; no auth-expiring getter remains in session custody and no
cumulative counter resets. Host BoundedConnection enters Play only after full
configuration/bootstrap gates and charges at most16 complete framed envelopes
before payload decode/model mutation. Shutdown reserve is isolated; final actual
shutdown OS count survives intentional close. Public admission stays blocked.

The separate ignored actual_bounded_loopback_pipeline is source-only, compiled
but UNRUN, with explicit M80 intent and predeclared10s auth/30s whole deadlines.
Legacy actual_closed_loopback_pipeline remains its10s diagnostic path. Parent
reports M77 verification was platform-blocked during preparation; no runtime
result exists and this task did not recreate or reroute it. Full joining, native/
TLS/TCP continuation and worker cleanup remain unverified. Read the
[M80 bounded-session source handoff](../../docs/M80_BOUNDED_SESSION_SOURCE_HANDOFF.md)
for exact source/validation scope and remaining gates.
