# Independent Railway60 profile review

Reviewed branch `feat/railway-playtest-60s-20261018` against
`9e892c6a0e4d00d0c00c65035a72671e85940f2c` on 2026-10-18. A separate reviewer
agent reviewed all changed source, tests, local dependency manifests/locks,
entrypoint, operator documentation and provenance. One blocking shutdown defect
was found and resolved during review. No unresolved blocking finding remains in
the reviewed source. Exact reviewed bytes are recorded in
`RAILWAY_60S_REVIEW_HASHES.json` (51 changed files; SHA256
`e271b4acbb8668a31e3f2db30034f62c0acbc757960840490fd241ca2ded42ed`).
The report and manifest exclude themselves to avoid self-reference. The final
Railway worker-window test also checks the full78s session rather than the
Diagnostic30s default; this final assertion correction changes no production code.

## Policy and ownership checks

The new pure local policy crate supplies two fixed choices. Diagnostic remains
the default; only the existing Railway composition selects Railway60 before
authentication/native construction. There is no peer, environment or CLI budget
override. Resource metadata does not create authentication or admission evidence.

The actual NativeLogin profile must match the immutable SessionPlan. Consumed
sealed cutover evidence supplies the policy used by service work, identity binding,
lifecycle and cancellation-budget conversion. The resulting sealed profile must
match the bootstrap before driver handoff. Existing auth-fresh conversion checks,
generation/attempt lineage, UUID membership and exact deadline comparisons remain.
Legacy conversion methods retain their Diagnostic guards. The native one-init
guard is unchanged: `ffi.rs` has no diff from the reviewed base.

Authentication remains ten seconds from accept. The same whole deadline is
declared as accept+78s before authentication and carried across the sealed owners.
Loading must complete by accept+15s. Actual readiness can only shorten the work
deadline to min(ready+60s, accept+75s); it does not renew the session or cipher pair.
Ordinary polling/input stops at that work deadline; output-only quiescence and
the final frame use the original whole deadline. The fixed loading cutoff derives
from whole minus63s. The document correctly states that a shorter supplied Railway
deadline conservatively shortens that cutoff; production supplies the fixed78s
shape. No shorter-deadline API is presented as a fresh60s guarantee.

Driver, gameplay and model allowances are coordinated at8192. Native directions
have independent8192-update and8MiB pre-call limits, with4096-byte segments.
Railway reservations represent update/byte dimensions independently; the original
StageSegments constructor remains Diagnostic. Fixed stage totals fit their
global profile limits. Actual native counters remain cumulative, failed admitted
calls are charged and no phase can borrow/reset/refund work. Wider integer counters
remain well within their checked fixed maxima.

Existing packet framing, buffer/outbox capacity, registry provenance and strict
unsupported-packet policy remain intact. Complete post-ready frames, including
control notifications, spend envelope and monotonic token-bucket credit before
classification. Gameplay/model policy can be selected only before model actions;
selection does not reset consumed counters. World geometry, movement/collision,
inventory semantics and the display-only neighbor halo remain separate limitations.

## Output and keepalive checks

Known output exhaustion is checked before model dispatch. The driver requires
4096 bytes of combined I/O headroom; the actual action hook requires eight remaining
Play output updates and4096 bytes. This conservatively covers the fixed response
outbox, deferred receipt ACK, one-time health and control output. The placement
regression checks unchanged world data, inventory, actor revision and pending ACK
on refusal. This does not claim rollback or delivery certainty if a socket/provider
fails after an otherwise admitted model operation.

Railway permits probe issuance with retained input to avoid indefinite starvation
under ordinary buffered traffic. The retained pre-probe byte count marks replies
whose prefix already existed before issuance, including incomplete prefixes.
Consumption decrements that count; such early replies remain refused even after
probe output drains. Existing partial-output custody, one pending correlation,
three-second response timeout and finite eight-probe limit remain. Fresh responses
and sustained tick/movement traffic work in the scripted transcript.

## Finding resolved during review

The first draft's final-frame write validation still used the old fixed2MiB driver
ceiling. Above2MiB of valid Railway I/O, subtracting the cumulative count could
underflow in checked builds or wrap in release builds. That was a blocking defect.

The final code preflights the complete shutdown frame against the active policy's
remaining I/O before staging, and checks actual writes against that same remaining
amount using saturating subtraction. Independently passing regressions cover
above-old-limit shutdown, exactly reaching16MiB, one-byte-over refusal before
staging, partial writes, one-time closure and transport drop. Work/whole deadline
tests additionally show that expired work refuses input while quiescence remains
possible, and expired whole lifetime prevents the final write.

The initially stale native64-update comment was corrected. Documentation also
distinguishes virtual clock transcripts, actual wall-clock driver qualification
and the separate native fixture. No unresolved finding was deferred behind a
claim of successful live qualification.

## Independent verification

With installed tooling, offline locked dependencies and one compiler job, the
reviewer independently ran:

```text
cargo test --offline --locked -j 1 -p ironleaf-host --lib railway60_tests
cargo test --offline --locked -j 1 -p ironleaf-host --lib railway_keepalive_remains_finite_at_eight_with_one_pending_reply
```

The final short-driver run passed eight tests; its one explicit long qualification
was ignored as intended. The separate eight-probe boundary test also passed.
Coverage includes rate/burst refusal, exact frame/envelope/poll/I/O/model limits,
precommit refusal, partial/early probe traffic, work/whole deadlines and final
shutdown boundaries. The reviewer did not repeat the long/native qualification.

Independently compared all eight changed Cargo.lock files against the base using
registry package name, version, source and checksum: every registry identity set
is unchanged. Only local policy dependency wiring was introduced. Reviewed the
new local crate manifest and package metadata; it inherits private workspace
publication/license/lint settings and adds no registry dependency.

The parent's broader results are separate evidence: workspace903 passed with the
explicit long test ignored by default and run separately; Railway39; standalone
budget13, auth-json27, admission-feature45, cutover23, HTTP10, service-HTTP18,
native-feature19 plus the explicit native fixture; final Clippy warnings denied.
Those suites were not independently repeated by this reviewer.

Reviewed the final mechanical RESULTS record and verified every referenced log's
SHA256 against its local bytes. Both embedded resource records match the separate
parent JSON records exactly. The manifest records 14 supporting logs/resource
records alongside the changed-file hashes. The PR document now names the actual
RAILWAY_60S_RESULTS.json and RAILWAY_60S_REVIEW.md handoff files.

## Resource qualification scope

Reviewed the original long-driver test source and
`/workspace/ironleaf60-wall-resource-results.json`. The parent executed a real
monotonic60-second mock-transport workload under30CPU-seconds,1GiB address space,
128 descriptors, no cores and a72s external timeout. Reported result: exit0,
60.05692582s wall,0.228641 user plus0.011381 system CPU-seconds,6236KiB peak RSS.
The test exercises20Hz movement/tick notifications, placement/break effects, six
keepalive exchanges and real-deadline quiesce/final closure. It does not exercise
real sockets, account authentication, a game client or native crypto callbacks.

Separately reviewed the test-only fixed-secret Linux OpenSSL3.5.9 workload and
`/workspace/ironleaf60-native-resource-results.json`. The parent ran2406 incoming
and36 outgoing updates on retained AES/CFB8 contexts in a fresh process under the
same CPU/address-space/descriptor/core ceilings and a20s external timeout.
Reported result: exit0,0.032892586s wall,0.016221 CPU-seconds,6128KiB peak RSS.
It creates no account/session/admission authority and is not an end-to-end or
60-second native/socket benchmark.

The explicit native fixture is ignored in the ordinary combined suite because
an existing fixture also initializes the one-use native owner. The initial
combined attempt refused under that unchanged guard; separate fresh processes
passed. Neither the guard nor runtime checks were relaxed to obtain those results.

The reviewer observed neither long run directly and did not perform native,
account, network, game or reference execution. Parent resource records and their
hashes are included in the review hash manifest. Mock/virtual results and separate
native samples are not represented as actual hosted client performance.

## Remaining gate

The existing deployed base reached real loaded/ready/Play. This distinct candidate
still requires an explicitly approved deployment and fresh client attempt to
establish supported interaction through the new interval. Fragmentation, blocked
writes, rate/byte abuse or failed checks can end an attempt early. CPU/AS/FD limits
were not expanded by these measurements. The210s worker budget and215s external
TERM watchdog remain finite, with the existing two-second KILL follow-up.

Online authentication, UUID restriction, TLS/provider checks, cleanup and the
existing deployment destination remain required. No merge, push, deployment,
publication, volume access, Windows/helper work or gameplay expansion was performed
or authorized by this review. No clean-room or legal-clearance claim is made.
