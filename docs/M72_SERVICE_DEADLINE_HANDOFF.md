# M72 absolute service/transport supervision

New isolated source revision. M70 qualification remains pinned to
c020dd2d9f5ab3b563bf230c5cf28614866e0b6c; its completed parent receipt is in
[M70 relay](M72_PINNED_M70_QUALIFICATION_RELAY.md). Neither that receipt nor
M69's old native smoke receipt covers M72. Native/cutover sources are unchanged here.
Production graph/lints, main and Railway remain unchanged. Admission stays closed.

## One deadline through actual transport

Service constructs one AttemptBudget from its caller's absolute Instant deadline
and cancellation, then retains the existing exclusive one-shot ConnectionOwner
request. A successful request creation still burns its nonwrapping attempt even
on refusal/drop. Private discovery selection, exact requested name/hash binding,
role/stamp checks, bound profile and both held body/permit owners are unchanged.
The public result is always AdmissionBlocked, never an identity grant.

Both fixed requests receive a borrow of the SAME budget. Reqwest's request timeout
is narrowed to remaining duration. The send future and every response.chunk future
are supervised by persistent watch cancellation and an absolute Tokio timer.
Registered expiry/cancellation wakes suspended supervision and drops owned work
on refusal. Priority checks precede work polling and publication of a ready output.
The service checks the budget before shared client construction. Returned bodies
clone the original budget, with no refresh, and recheck it on bytes access. Body
expiry/cancellation does not destroy retained owners automatically: permits stay
charged until drop, as before. Escaped borrows/copies confer no ongoing freshness.

This fixes the source seam where short service deadlines were only checked after
separate ten-second awaits. It does NOT prove a scheduler-independent wall bound,
interrupt synchronous work in a poll, stop started blocking DNS/NSS/native work or
establish physical socket abort. Client initialization/parser/header staging and
native/OS allocation still require their own resource policy. No task/thread is
spawned by this helper. Production use must supply an enabled Tokio time driver;
without it admitted supervision is unsupported. DNS/NSS lifetime remains an
independent gate, even when the HTTP future and logical permit have been dropped.

## Exact graph and source evidence

The new original attempt-budget-candidate is isolated/publish=false/unsafe forbid
and retains all four security Clippy denies. It directly uses the already locked
Tokio1.53.2 (MIT), time/sync features; rt/test-util are test-only. Its three-package
lock includes only Tokio and pin-project-lite0.2.17, with exactly the old registry
source/version/checksum identities. HTTP/service preserve ALL161 prior registry
package blocks byte-for-byte, adding only original path nodes/edges. Counts are
163 HTTP packages and165 service packages. No production dependency or native
implementation/header/library/module/reference artifact is added or vendored.

Pure Rust budget and default service passed format, locked offline all-target
check, Rust no-run linking, warnings-denied Clippy and serial original tests:
seven budget mock/paused-time bodies; seven unchanged service mocks plus two
private-construction compile-fail doctests. Zero failed/ignored. The100ms budget
fixture advances Tokio test time60ms then the remaining interval to its SAME
absolute Tokio deadline plus1ms (avoiding clock-origin drift), checks timer wake BEFORE repoll,
confirms no extra work poll and drop, and shares one send/read deadline. Other
fixtures cover pre-refusal without work polling, cancellation wake/drop/priority,
multiple waiters/late subscription and dropping pending custody. Std monotonic
checks are not advanced by paused Tokio time; the timer behavior is tested
separately. Registration-race safety also relies on pinned watch API semantics;
no exhaustive cross-thread schedule or wake-latency proof is claimed.

Jobs2/incremental0, format60s/checks180s with5s kill grace. Tests used owned TMP,
serial execution,2GiB virtual address/128MiB file/256-descriptor per-process limits;
both runtime roots were empty afterward. Logs:
/tmp/ironleaf-{attempt-budget,session-service}-{fmt,check,link,clippy,tests}-m72.log;
/tmp/ironleaf-http-fmt-m72.log. Roots are recorded in
/tmp/ironleaf-m72-checks-root.txt and the two *-tests-root-m72.txt files.
Locked offline Cargo metadata resolved both full graphs without executing builds.
HTTP formatting passed, but HTTP/optional service-feature Rust type checking,
foreign compilation/linkage, HTTP units, feature doctest and loopback runtime are
UNQUALIFIED here. This worker never builds/links/executes against system3.5.7 as
a substitute for the qualified receiver. Default tests are not HTTP evidence.

## Finite qualified receiver matrix

First verify the new immutable commit/tree and all three source SHA inventories.
Use the existing exact approved native/TLS/runtime input custody. Compile locked
offline HTTP and service-http all targets, no-run link, Clippy warnings denied,
and feature doctests; keep compiler/runtime evidence separate. The four HTTP units
must run serially for the shared eight-slot permit fixture. The current held-body
unit measures cancellation/drop, not a live body-expiry timer. M70 matrix remains
on its old pin. Parent owns execution approval and containment for this new pin.

In an isolated original loopback harness, with no real account/service/reference
operation or public URL/client override, preserve the fixed HTTPS host routes and
normal certificate/hostname validation. Propose these finite additional cases:

1.100ms budget, headers held beyond it: supervise must refuse, export no body,
  drop pending Rust custody and release the logical attempt permit.
2. Discovery completes after about60ms; verification stalls past the ORIGINAL
  100ms deadline: no timeout refresh or candidate result. Record measured elapsed
  time independently, under a finite outer watchdog rather than promise precision.
3. Valid declared body split across the original deadline: refuse without partial
  body/profile publication; include a pending second chunk that never wakes itself.
4. Cancel while send waits, while a body chunk waits and before first poll: wake
  refusal, no additional work after observed cancellation, no exported candidate.
5. Cancel after a complete held body and separately let its ORIGINAL deadline
  expire: as_bytes refuses while its permit stays charged until owner drop.
6. Hold both actual service bodies in an AdmissionBlocked result; cancel/expire
  either budget, reject later data access, retain both permits until discard/drop.
7. Drop service future after discovery while verification is pending: both body
  and request custody release, same successful attempt stays burned, and the
  old attempt cannot be reused. After outstanding custody drops, the existing
  owner can create a fresh next-numbered attempt in the same generation; explicit
  reconnect separately changes generation. Preserve those original semantics.
8. Repeat under the loaded crate's shared eight-slot pool to check refusal/release;
  do not infer resolver/process resource bounds from permit reuse.

Record actual send/read wake/drop and runtime resource observations. Detached
DNS/NSS termination is NOT established by any of these outcomes; qualify its
separate containment/lifetime policy. Preserve existing status/TLS/redirect/header/
encoding/body refusal matrix. Finite PropertyMap/action static facts and M70 DER/digest correspondence are
recorded in the relay; Gson edge cases/downstream action handling, stronger native
ERR/cutover/failure tests and same-private-attempt evidence for
eventual admission remain independent work. No security gate is broadened.
