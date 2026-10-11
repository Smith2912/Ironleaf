# M73 bounded profile and private composition source

Parent accepted M72 at22c2eb9fe1ad83714a4e32f0f0aa4ef11ba99500 for separate
HTTP qualification. Its exact source/receipts are not shifted to M73. Completed
M70 native/profile correspondence remains scoped to c020dd2d9f5ab3b563bf230c5cf28614866e0b6c,
recorded in M72_PINNED_M70_QUALIFICATION_RELAY.md. No new qualification result is
invented here. Source worker performs original parser/private-state tests only.

## Resolved metadata, explicit stricter policies

M73 incorporates both finite Authlib property forms and known action records.
Properties may be null, name-to-array object or name/value/optional-signature array.
Ordered repeated names survive, absent signature is None, known actions survive in
order with duplicates. No signature crypto/texture filter/action ban is introduced.
Compact32 and canonical36 lowercase UUIDs parse; optional returned name is metadata.

Unknown members/types, nonobject property elements, explicit null signatures,
coercions, missing mandatory fields and decoded duplicate JSON keys refuse. Unknown
or missing action enum values remain unverified Gson behavior and refuse as original
policy. Max16 properties/actions; names64 UTF16/256 UTF8, values4096 UTF8,
signatures1024 UTF16/4096 UTF8. JSON64KiB/depth16/tokens512/decoded8KiB/string4096/
comparison-credit1MiB remain unchanged. Values/total decoded data are intentionally
stricter than relayed wire32767 limits. Semantic preflight completes before fallible
vector/string staging; repeated object-name output adds at most16*256 bytes beyond
decoded data plus conservative48 returned-name bytes. No RSS/erasure claim follows.

Optional returned name must fit16 UTF16/48 UTF8 and, if present, match requested
name EXACTLY at bound-profile finish. This exact-case refusal is original policy,
not observed Authlib matching. Missing name provides no fallback/name attestation.
Properties/actions/returned-name getters check deadlines; service getters also
recheck both actual body owners. Generation/service-attempt getters are metadata
with freshness checks, never serialized connection identity or an authority token.

## Private crypto/service/lifecycle composition

The new standalone auth-admission-candidate has no production dependency/startup
edge. Its native-http source constructor requires actual NativeLogin and owns
NativeCutover/ServiceOwner/private request name/budget/cancellation/lifecycle.
Only its own successful native pair constructs the private hash. Service receipt,
UUID, name/hash replacement, endpoint and mock providers cannot be injected into
candidate construction. Caller-supplied name is a request claim, not identity proof.
Host still must attach the owner to the real socket/Hello state.

An admitted first poll burns one composition attempt before service awaits;
dropping an unpolled future or pre-refusal before begin does not start/burn it.
After begin, errors/drop keep it spent and close native cutover through a private
guard. Exactly one composition per lifecycle generation is explicit strict policy.
Successful result retains cutover, sealed profile/two bodies, bound lifecycle and
same hash/deadline/cancellation. Access rechecks all of those; result discard/drop
closes cutover/releases bodies. No mock can create public AdmissionCandidate:
default evidence is private/uninhabited, tests use only distinct private lifecycle
types. No capability factory, identity grant, LoginSuccess, configuration finish or
production admission consumer is added. Admission always QualificationIncomplete.

Outer attempts accumulate across generations; service reconnect resets its attempt
counter, so they are compared to separately captured expected values, not equated.
Physical borrows, not copied numbers, bind owners. Reconnect stages all fallible
new name/budget/cutover inputs after counter preflight, then commits without await
or external mutation. Supplied new NativeLogin is consumed on staging failure,
existing owner metadata preserved. Live future/result borrows prevent reconnect
or cutover mutation. Native one-context-construction policy still prevents practical
same-worker reuse; this is not a reusable server factory or native cleanup proof.

KEY/cipher request drain, canonical framing, encrypted coalesced tail including
prefix, stream offsets/backpressure and fixed encrypted refusal stay in the existing
cutover. Staging refusal latches a closing policy that forbids a subsequent
composition while retaining pending encrypted output for drain. This latch is
source-reviewed; receiver must verify refusal-before-composition makes no HTTP
request and does not discard/retransform pending output. Logical consume counts
do not prove socket writes. Shared cancellation is
checked on owner operations in addition to deadline; underlying M72 HTTP supervision
is unchanged. No compression/Success/admission cutover is introduced or omitted by
compatibility claim. Original core startup/slice-check/bootstrap assembly is intact.

## Chosen DNS lifetime policy

Require a fresh externally contained single-attempt worker with a hard12-second
whole-worker lifetime for a<=10-second budget, watchdog starting BEFORE native/DNS
work. On deadline/cancel/fault kill the entire contained process/cgroup/PID namespace
including blocked NSS threads/descendant helpers, await/reap and verify no survivors
before releasing external capacity. Prevent helper escape and preserve finite
CPU/memory/PID/FD/network rules. Library required_dns_policy is only a requirement
descriptor, with no public assertion-to-proof conversion. This source does not
configure/validate the external supervisor or prove resolver termination. Logical
future/permit drop is never that evidence. Worker startup/runtime/native bounds
and supervisor scheduling still need exact qualification; admission stays closed.

## Source validation and finite receiver work

Default graphs passed formatting, locked offline all-target check, Rust no-run
linking, warnings-denied Clippy and bounded serial tests: auth JSON16 runtime plus2
E0499 borrow doctests; service8 mock bodies plus2 E0451 private-construction docs;
admission6 PRIVATE lifecycle bodies plus1 E0451 private-candidate doc. Zero failed/
ignored. Jobs2/incremental0, format60s/checks180s and5s kill grace; owned runtime
TMP roots empty afterward,2GiB virtual-address/128MiB file/256-FD process limits.
Logs /tmp/ironleaf-{auth-json,session-service,auth-admission}-
{fmt,check,link,clippy,tests}-m73.log and root files *-tests-root-m73.txt plus
/tmp/ironleaf-m73-checks-root.txt. Compiler was1.99.0, not actual MSRV1.85 testing.
Fixture-only initializer style and intentional uninhabited-default representation
were corrected for warnings without adding a lint allowance or public factory.

Optional native-http bridge/type/borrow/Send/Sync/link/runtime is UNQUALIFIED here;
no native linking/execution or substitution of local system3.5.7 ran. Source review
is not compiler/runtime evidence. Receiver must compile exact feature all-targets,
warnings-denied Clippy, feature docs, live-future/result borrow negatives and
thread-confinement negatives. Then finite original qualified fixtures must show
same actual key/request/hash -> fixed actual service response -> same owner and
generation, drop/cancel/error closure, no second composition, name-policy mismatch,
retained property/action metadata and both body leases, no public evidence injection,
socket/cipher cutovers, and actual12s worker kill/reap with blocked resolver/helper
containment. Unsafe/native test helpers remain independently reviewed and test-only.
M72 qualification stays pinned separately; no live account/reference permission is
implied by this source artifact.

HTTP/native/cutover/budget inventories are unchanged from M72. New admission lock
contains171 packages: ALL161 original registry blocks unchanged and ten original
path packages. Auth JSON remains std-only; service lock/registry graph unchanged.
All manifests keep publication disabled and required lints. Remaining gates include
Gson edge/error behavior, native constructor/ERR/cipher faults, actual TLS/service
consumer, DNS isolation, optimized oracle/timing, secret destruction and reviewed
production admission integration. Main/Railway/production graph remain unchanged.
