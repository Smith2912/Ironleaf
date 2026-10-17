# M80 completed-auth bounded-session source handoff

Base accepted M79: commit `97d1bb29c179e20eb7e8b1dd44e4e262561901e9`, tree
`97fe407d5195c8a64e458a6e24305afec5245537`. Private rewrite branch only; exact new
commit/tree are reported after ordinary publication. This checkpoint implements
the parent-reviewed success-only contract. No new process/cgroup/resolver backend
is required or introduced for successful request completion. Public admission and
runtime/host qualification remain closed.

## Successful authentication completion and failure scope

The actual service path uses a fresh noncloneable AuthAttemptTransport with a
private reqwest Client, using the same pinned builder policy: fixed HTTPS routes,
HTTP1 only, no proxy/redirect/retry/compression and zero idle pooling. No client
handle is exposed. Exactly one discovery and then one verification request may
begin; each stage burns before its await. An in-progress future drop/error leaves
the sequence unusable. Complete response status/URL/head/body-end checks precede
its opaque CompletedAuthRequests. Completing consumes transport and drops its
client owner; no further request entry remains.

The two successful requests' default GAI JoinHandles were awaited before
connections under pinned reqwest0.13.5/hyper-util0.1.21. TCP address racing uses
completed DNS results, with pooling/speculative checkout racing disabled. The
[contract source trace](M80_COMPLETED_ATTEMPT_CONTRACT_PROPOSAL.md) records exact
paths and source hashes. Completed lookup and body work is the claimed fact;
HTTP1 dispatchers/native-global resources/runtime threads are not claimed reaped.
Residual asynchronous connection teardown remains charged to the SAME bounded
worker/runtime resource ownership through final externally observed cleanup.

Service consumes the actual completed-request custody with its sealed BoundProfile
and request values into AuthWorkComplete (ReleasedProfile is its compatible alias).
Both Rust response buffers/permits drop before publication, with original auth
freshness/cancellation checked before and after. No copied UUID/hash/boolean/count,
host receipt or mock constructs successful continuation. Mock release still tests
local custody but its into_session is explicitly refused. The completion is
physically carried with the same sealed profile/connection borrow and consumed
once, not an independently reusable cleanup token.

Timeout, cancellation, dropped in-progress request, resolver/service error or
uncertain completion creates no continuation capability. Root composition remains
burned, cancels/closes its same socket/pair, and cannot reconnect/reuse that owner.
Outer resource capacity must remain held until the owned-worker kill/reap/emptiness
contract is runtime-qualified and completed; local connection-lease release is
not an external cleanup receipt. An unpolled future starts no request/work.

## Consuming same-connection session transition

PendingSocketLogin::new_with_plan retains an immutable SessionPlan before KEY and
first cipher use. Auth deadline<=10s and whole deadline<=30s are declared before
authentication; the source receiver declares them before native initialization.
No caller can extend the actual transition by passing now+duration.

ConnectionAdmissionOwner::obtain_bounded_session obtains its own actual candidate
and consumes Evidence. NativeCutover::into_bounded_session requires the concrete
combined AuthWorkComplete, original plan/auth deadline correspondence, same native
hash, fresh cancellation/profile custody, empty staged output/plaintext and exact
cumulative native usage. It moves the original Owner/pair into NativeSessionCutover,
changes active expiry only to the already declared whole deadline and enters
Bootstrap. Root consumes lifecycle and budget and moves the SAME socket custodian,
listener lease/cached nonce and cancellation into distinct BoundedSessionOwner.
No replacement socket/key/context/cipher or counter reset exists. Every intermediate
failure is guarded by old Evidence Drop or transfer guard/native Drop; complete
custody is published only after checks pass.

BoundProfile moves its ParsedProfile object and private owner borrow into
SessionBoundProfile. Session getters use whole-session freshness; original auth
expiry remains immutable audit metadata, with no expired Evidence getters used.
The low-level syntactic profile/budget conversion primitives alone grant no auth
or cleanup authority. The actual wrapper only takes deadline from its installed
native plan, and completion/budget preserve original cancellation rather than a
caller-supplied replacement. Sealed BudgetClock admits only auth/session budgets.

NativeSessionCutover enforces actual cumulative attempted updates/bytes before
and after each call, including failed admitted work. All four stage credits share
lifetime maxima64 updates/256KiB per direction, each nonempty update<=4096. Bootstrap,
Play and Shutdown credit cannot be borrowed across stages; no reset/refund/reentry.
Shutdown is absorbing and retains isolated output credit. Its final actual OS
write count is returned even when the last successful drain intentionally closes
the pair/socket. EOF/error/stale cancellation/refused crypto clears/closes custody;
read-only getters refuse stale data and retain bounded custody until Drop/supervisor.
No compression is introduced.

## Model dispatch and exact action definition

A separate BoundedConnection facade retains an absolute<=30s deadline and finite
4096 polls/320 frames/2MiB diagnostic safety ceilings (native quotas remain stricter).
Legacy DiagnosticConnection keeps its ten-second constructor/behavior. Generic
transport callbacks establish no auth authority; only the sealed actual session
transport charges its own NativeSessionCutover ledger.

Bootstrap covers Finished/drain/Login ACK, the actual one-core configuration echo,
33 omitted-data frames, Finish/drain/ACK,16 bootstrap packet roles and actual
batch/loading/teleport gates. Play begins only after these model gates are ready,
configuration is complete and all retained host output is drained. Polls, writes,
partial segments and ticks cannot enter Play early or replenish action credit.

Counted action = every complete outer framed payload received after entering Play,
before payload decode or trusted_payload/model mutation. This includes invalid,
rejected and repeated control envelopes after Play. Bootstrap controls are bounded
by Bootstrap native/frame/poll credit instead. Both host and native session enforce
sixteen such envelopes. Envelope17 is refused before callback/model mutation;
policy callback refusal also precedes mutation. Ticks consume existing poll/output
credit and never reset the count. Actual native segmentation independently spends
update credit and can exhaust a reservation earlier.

## Receiver source and qualification boundary

The historical M77 pin `ca8bf7e104d3ac2af38bdfab8d175b564d225f44`, its22-case/max19-key
qualification accounting and all older receipts remain unchanged. Parent reports
that separate qualification task ended with a platform cybersecurity flag while
preparing its fixture; no runtime result was produced. This task does not recreate,
reroute or execute that blocked qualification work.

A separate ignored product source entry is
handoff::receiver::actual_bounded_loopback_pipeline, with explicit intent
IRONLEAF_M80_BOUNDED_FIXTURE=qualified-receiver. It is compiled only by test/native-
http; it has not executed. It builds both absolute deadlines and fixed stage
reservations before native initialization, then uses new_with_plan and consuming
run_bounded to carry Finished/config/bootstrap/actions on the SAME socket/pair.
Its source reserves incoming2 Auth updates,32 Bootstrap,16 Play; outbound Bootstrap
uses existing fixture estimate minus16 model segments, Play16 segments, shutdown
one512-byte segment. Each reserved ordinary segment is<=4096; SessionPlan rejects
all aggregate excess before native construction. Fixed actual control transcript,
fragmentation and counters still require runtime qualification. Existing ignored
actual_closed_loopback_pipeline retains its legacy10s constructor and is not new
session proof. No TLS server/controller/oracle or verification task is launched.

Any later runtime work must be explicitly unblocked/authorized and qualify the
exact new source pin. A whole-session outer supervisor must cover the predeclared
whole limit: unchanged M77 twelve-second total termination cannot qualify thirty-
second play. Worker cleanup/capacity through session end remains unqualified.
Real-client joining, live authentication, external listener enablement, target
host containment and deployment remain separate gates. Railway's old fork remains
untouched; no weaker fallback, host security change or native-stack installation.

## Validation

Final exact checks, test counts and compile-only feature targets are appended
before publication. Source tests use original finite synthetic fixtures, <=2 jobs,
owned /tmp targets and60s outer test limits; native test binaries/closed runtime
entries are not executed here. OpenSSL-dependent source checks use only explicit
installed `/workspace/tooling/openssl-3.5.9`, OPENSSL_NO_VENDOR=1 and the reviewed
native-prefix build guard. No system3.5.7 fallback.

New cutover bounded-session feature references existing original service/http
packages. Its isolated lock now includes that existing graph: every third-party
package/version/checksum already occurs in the prior M79 auth lock, verified by
comparison. Auth lock adds only the original cutover->service edge. Workspace
lock and native feature alone retain their prior scope. Unsafe forbid and four
Clippy denies remain unchanged; no new FFI symbols/provider/handles are added.

Provenance: original Rust against the approved finite requirements and exact pinned
source-lifetime contract. No inherited Pumpkin source, game assets/registry datasets,
reference/game execution, account data, secrets, new third-party implementation,
public artifact or Railway mutation.

Final executed source checks:

| Target | Original pure tests/docs | Final build validation |
| --- | --- | --- |
| Workspace |780 tests (five new bounded-driver cases) | fmt/all-target check/no-run link/Clippy |
| Auth candidate/default |40 tests (two new lifecycle cases), one compile-fail doc | fmt/all-target check/no-run link/Clippy |
| Cipher/default |21 tests (staged whole/action accounting and final shutdown drain) | fmt/all-target check/no-run link/Clippy |
| Auth JSON binding |19 tests, five compile-fail docs | fmt/all-target check/no-run link/Clippy |
| Attempt/session budget |11 tests, one compile-fail doc | fmt/all-target check/no-run link/Clippy |
| HTTP transport |five pure tests (sequence burn), one compile-fail doc | fmt/all-target Clippy/check/link |
| Service/default and HTTP feature |11 default tests;12 HTTP-feature pure tests; five HTTP-feature compile-fail docs | fmt/all-target check/no-run link/Clippy |
| Native candidate/default |17 pure tests | all-target check/link via test/Clippy |
| Cipher/native-only | native runtime UNRUN | all-target check/no-run link/Clippy |
| Cipher/bounded-session | native runtime UNRUN | all-target check/no-run link/Clippy |
| Auth/native-http including both ignored receivers | native/TCP/TLS runtime UNRUN; four compile-fail docs | all-target check/no-run link/Clippy |

Every executed test passed; strict Clippy used `-D warnings` and existing denies.
HTTP-feature pure tests exercise only source state/mocks; no request/native FFI
entry was called. New closed TLS success/drop/cross-owner/counter-exhaustion receiver
runtime evidence remains **UNRUN**; source custody probes/tests/builds must not be
substituted for it. No real client join/live auth/worker qualification occurred.

Initial integrated checks found a test-gated loopback getter and two stale copied
field references, fixed before final passing checks. Clippy caught a test-only
non-Drop borrow release, corrected with a scope; service review fixed a redundant
builder closure and infallible match. No lint was weakened. Independent read-only
reviews found no blocking source defect in fresh request completion, consuming
physical custody or pre-mutation dispatch, and confirmed residual cleanup limits.

Captured root logs: `/tmp/ironleaf-m80-workspace-*.log`,
`/tmp/ironleaf-m80-auth-default-*.log`,
`/tmp/ironleaf-m80-bounded-native-http-*.log`,
`/tmp/ironleaf-m80-cipher-native-*.log`,
`/tmp/ironleaf-m80-native-default-*.log`. Cipher agent captured final logs:
`/tmp/ironleaf-m81-cipher-default-*.log` and
`/tmp/ironleaf-m81-cipher-bounded-*.log` (file label does not create a separate
published M81 milestone). Service/HTTP logs:
`/tmp/ironleaf-m79-cleanup-aWnYy3/*.log` (label is historical working directory).
Binding/budget results above are agent-observed tool outcomes; no separate stdout
log was saved by that agent. Generated package-local targets were removed after
validation; source/test roots contain no unpublished draft artifacts. Package
SHA256SUMS refreshed for changed manifests/locks/source/README files.

Across executed suites there are905 distinct original unit/regression bodies:
780 workspace +40 auth +21 cipher +19 binding +11 budget +5 HTTP +11 service
+17 default-native =904, plus one HTTP-feature-only mock-completion refusal case.
Sixteen distinct compile-fail documents passed (binding5, budget1, HTTP1,
service/http5, auth/native-http4); repeated default documents are counted once.
None is a real client/TLS/native-pair/host cleanup success receipt.
