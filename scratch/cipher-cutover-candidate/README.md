# Isolated original KEY-frame cipher cutover

This socket-free standalone candidate uses original Java/wire path crates. Default fixtures use only an original mock byte transform. The optional native feature consumes the separately reviewed NativeLogin/NativeDuplex; it requires an exact qualified native receiver, not this worker's system3.5.7. There is no socket, listener, executable, account/service request or production LoginGate consumer. Production unsafe forbid/four Clippy denies remain unchanged; this package also forbids unsafe.

Construction consumes one native login owner and frames its exact cached public DER and four-byte challenge. Parent-relayed contained26.3 facts confirm empty server ID, true authentication and162-byte RSA1024/e65537 SPKI with NULL parameters; source framing is not client acceptance. Both DER162/294 sizes are supported structurally; 2048 remains an offline fixture mode, not client compatibility. Hello array cap294 is distinct from KEY ciphertext array cap256. The initial outer-framed request is plaintext and must logically drain before KEY processing. Input may be retained while output drains. A zero or partial consume never activates the cipher, and consume counts are trusted host assertions rather than socket-delivery receipts.

The owner buffers at most8192 input bytes, checks one uncompressed complete KEY frame with maximum body517/prefix3, and reencodes the whole frame to require canonical outer length, packet ID and array lengths. This stricter policy is original. Trailing coalesced bytes stay raw; they are not parsed as plaintext packets. All fallible canonical staging occurs before the one-use paired crypto call. On successful response, the raw encrypted tail—including its outer prefix—is transformed once in segments at most4096 into a private8192 plaintext buffer. Only after every segment succeeds is the pair/cutover published. Partial transformation failure closes, clears buffers and drops both directions, preventing retry or partial plaintext observation.

Later input continues the same retained inbound cipher offset. Pending plaintext backpressure refuses new input without transforming it. Plaintext may be logically consumed in partial counts; no decompressor or admitted play/configuration packet dispatcher exists. The native backend retains its64-update-per-direction/256KiB lifetime bound; mock fixtures do not qualify actual CFB8 or native resource usage. Buffer caps are logical, not RSS guarantees, and future transport must retain any unaccepted bytes.

The normal refusal output is a fixed Login Disconnect stating Authentication unavailable. Packet encoding and outer framing precede encryption. Zero/partial output counts retain already-transformed ciphertext, with no second transform per write. Complete disconnect drain closes the owner. Native/capacity/invalid-consume/explicit-transport faults are terminal; ordinary output/plaintext backpressure, repeated process_key misuse and preencode failure preserve state. No LoginSuccess, SetCompression, configuration-completion or admission API exists. Compression and broader transition handling remain unimplemented; no safe-omission/client-acceptance claim is made.

The signed hash accessor borrows the successful native pair's material; it is not an authenticated identity, HTTP receipt or network permission. The actual connection must attach this owner only after its appropriate Hello/KEY state, with verified control-write receipts and failed-write close. This component's logical counts alone prove no underlying transport receipt. The native one-context-attempt limitation also prevents treating it as a reusable server adapter.

Eight original mock bodies cover plaintext-request drain, every KEY split, encrypted tail prefix/continued-offset custody, second-segment failure and malformed frames, fully framed encrypted refusal with zero/partial writes, terminal capacity/transport failures, and separate294-DER/256-ciphertext bounds. Native optional code has no local foreign linking or runtime evidence; new-source pipeline results will be recorded in the milestone handoff. All production network admission remains closed.

M71 adds an absolute host-supplied Instant deadline to NativeCutover::new. It must be in the future and at most ten seconds after constructor entry. This is an original conservative policy for this blocked candidate, not a reference timeout fact. The deadline does not reset on progress, partial writes or backpressure; native login construction happens before this owner and is not bounded by this deadline. Every mutable transport boundary checks expiry before work, paired response/refusal encryption recheck after encoding, each inbound segment checks before/after transformation, and incoming/KEY/refusal paths recheck before publishing newly staged state. Observed mutable expiry clears Rust buffers and drops both native directions/backend; the first operation returns Expired and later operations return Closed. No automatic timer, native-call interruption, fault-cleanup qualification, optimizer-resistant erasure or socket-write deadline follows.

Output and plaintext views now return Result, as does the native hash view. Immutable expired access refuses with Expired without dropping the owner; the host must call poll_deadline or another mutable boundary (or drop) for observed-expiry cleanup. A borrowed slice/hash or copied value can outlive a subsequent deadline crossing and carries no continuing freshness or permission to transmit. The actual transport must enforce its own scheduling/write cancellation. Closed views explicitly refuse with Closed rather than return an empty slice. Two deterministic additional fixtures inject private expiry across four phases and all six mutable boundaries, verifying zero new response/decrypt calls, clearing/drop and absorbing closure; the pre-encryption expiry guard is source-reviewed without a mock encryption counter; invalid constructor deadlines refuse before backend work. No sleeps or resettable public deadline/clock API exist.

M75 adds two private negative fixtures (ten current bodies total): byte-identical
request output in two owners cannot transfer drain/KEY authorization or close
custody; expiring one owner cannot advance another's retained plaintext/pair
offset. They use only original mock byte transforms and no sockets/native calls.
They are partial evidence for the socket-bound design in
../../docs/M75_CONTAINMENT_AND_SERVER_DECISION.md, not actual TCP association.

M77 adds stage_diagnostic_output: one nonempty plaintext segment<=4096 on the
EXISTING live pair, refusing retained plaintext/output/refusal mixing and checking
expiry before/after transform. It retains ciphertext across partial writes and
requires equal output length; crypto/capacity/expiry failures close. It exposes no
native handle, key, reset, profile, identity or admission capability; NativeDuplex
already had a bounded raw stage-outgoing primitive. Normal ConnectionAdmissionOwner
hides this cutover; only a PRIVATE test+native-http continuation encodes Finished/
configuration with actual sealed service evidence. Native64-update/256KiB quotas
remain cumulative and unchanged. Three new pure mock bodies (13 total) cover
staging/partial output/offsets, guards/caps/refusal mixing, failure/expiry; no native
quota or actual TCP validation is implied. See M77_SAME_SOCKET_CLOSED_HANDOFF.md.

M78 adds pre-KEY generate_session_nonce delegation to the same retained native
backend and readonly cipher_usage metadata from the same live pair. Deadline
checks remain unchanged. RNG failure closes; missing post-KEY backend refuses
without replacing/resetting a cipher. Metadata proves no admission, peer delivery
or cleanup. No new mocks in this package;13 defaults pass. Metadata-only native
compilation is separate from qualified foreign linking/runtime evidence.

M79 adds a noncloneable SessionPlan and NativeCutover::new_with_plan. Plans are
attached before KEY tail processing or any cipher update. Auth deadline remains
immutable and at most10 seconds; whole deadline is predeclared at most30 seconds.
The plan supplies actual native segment lengths for auth/bootstrap/play/shutdown,
with total64 updates/256KiB per direction and each nonempty segment<=4096. At each
actual call, the auth/shutdown ledger first reconciles the SAME pair's cumulative
usage, refuses exhausted stage credit before native use, charges an admitted
attempt, and reconciles again even on failure. Failure closes without refund or
counter reset. Shutdown credit is separate from auth credit. Pending partial OS
writes continue to spend no additional updates. Four new pure mock tests cover
pre-call limits, failed-attempt accounting, inconsistent counters, coalesced tail,
fragmented-update exhaustion, reservation/deadline checks and shutdown separation.

No cleanup-bound transition exists in this component: bootstrap/play reservations
remain unusable, the whole deadline never replaces auth expiry, and no actual16-action
play ledger runs. The legacy NativeCutover::new path remains the diagnostic
10-second/64-update path; existing configuration diagnostics using that path do
not enforce SessionPlan reservations. No compression or admission is introduced.
Default17 tests and all-target Clippy passed; native source/link checks and runtime
qualification are separate receipts, with no native runtime execution here.


The private Ledger now includes Auth/Bootstrap/Play/Shutdown state and a16-action
counter. Only cfg(test) functions carrying a private original MockCleanup token
can enter continuation. Bootstrap/play/shutdown after continuation enforce the
original whole deadline, retain cumulative native work across stage boundaries,
and spend only that stage's reservations; shutdown is absorbing. Auth shutdown
continues to enforce auth expiry. The action cap neither replenishes on stages nor
borrows shutdown credit. Three additional pure tests exercise all64 cumulative
updates per direction, all16 actions, shutdown exclusion and distinct immutable
deadline semantics. No native/public transition or cleanup factory exists, so
actual planned owners still run only Auth/Shutdown under the auth deadline. This
future ledger is source/test preparation behind closed admission, not playable
or native/runtime evidence.

M80 validation for this future-phase preparation: default formatting/all-target
check/no-run link/all-target Clippy with warnings denied passed;20 pure tests
passed within a60-second watchdog. The native feature separately passed all-target
check/no-run link/all-target Clippy using explicit OPENSSL_DIR and
IRONLEAF_OPENSSL_359_PREFIX=/workspace/tooling/openssl-3.5.9, OPENSSL_NO_VENDOR=1.
Native test binaries were not executed. Owned target root was
/tmp/ironleaf-m80-cipher-check; no runtime/host/admission qualification follows.


M81 supersedes the M79/M80 closed-transition source gap with an optional
bounded-session feature (native + the existing session-service/http path crate).
NativeCutover::into_bounded_session consumes actual opaque AuthWorkComplete and
returns NativeSessionCutover together with the sealed SessionProfile. The cutover
requires an already attached SessionPlan, empty pending plaintext/output, exact
original auth deadline equality, sealed request hash matching THIS pair's native
hash, fresh auth before/after consuming release, and consistent cumulative usage.
Comparison adds binding to the sealed completion; copied hashes/UUIDs alone cannot
construct completion or enter continuation. The original Owner and cipher pair
move directly; no replacement/reset/new backend or native symbol occurs.

Bootstrap uses its reserved segments and the original predeclared whole deadline.
enter_play is transport phase accounting after actual host ACK/loading checks;
it requires empty pending buffers and grants no identity/public admission. Play
uses its own reserved segments; action charges before mutation and closes at the
17th attempt. stage_shutdown_output takes appropriate already-framed shutdown
bytes, uses only shutdown reserves and closes on complete drain. Partial writes
retain ciphertext without new updates. Drop clears Rust staging and drops the
same pair. Session profile cancellation and the actual socket stay with the
receiver's physical owner; no host assertion or boolean cleanup receipt is used.
Production public admission and external listeners remain closed; new-feature
compilation/link/runtime receipts must be stated separately for the exact pin.


NativeSessionCutover::consume_output reports whether a successful final shutdown
drain intentionally closed the owner, allowing the physical receiver to return
the completed OS count and close without polling an already closed pair. Errors
never report a successful drain. One additional source-only mock checks zero and
partial drains, exact final close, retained charges/no extra transform, closed
absorption and shutdown credit refusal before native use.

M81 checks on this source: default formatting/all-target check/no-run link/
all-target Clippy (-D warnings) passed and21 pure tests passed under a60-second
watchdog. The bounded-session feature separately passed all-target check/no-run
link/all-target Clippy with explicit3.5.9 prefix and OPENSSL_NO_VENDOR=1; no native
binary was executed. Captured stdout/stderr logs are
/tmp/ironleaf-m81-cipher-default-{fmt,check,link,clippy,test}.log and
/tmp/ironleaf-m81-cipher-bounded-{check,link,clippy}.log; target root is
/tmp/ironleaf-m81-cipher-check. Receipts apply to the checked source, with final
commit/tree binding owned by the parent. No runtime/client/host admission receipt.
