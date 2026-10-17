# M79 source policy enforcement and local service release

Migration baseline verified exactly: private `Smith2912/Ironleaf`, rewrite branch
`rewrite/ironleaf-original-foundation-20261011`, M78 commit
`15e2ef747afac7bea7bf7c4d0101be8c875fcf4c`, tree
`05f0cf8c8a0cc0585972da0c692dbdbf073848b2`. Saved M50 checkout was clean and
fast-forwarded without dropping edits. No repository `.agents` skills were present.
Root AGENTS and M77/M78 handoffs governed this bounded original source work.

## Concrete source changes

`NativeCutover::new_with_plan` consumes an immutable, noncloneable SessionPlan
before KEY or any pair update. `PendingSocketLogin::new_with_plan` retains that
plan through introduction and transfers it into the same cutover before raw KEY
and encrypted-tail processing. Plan auth deadline is the original socket/service
budget deadline; whole deadline is predeclared metadata with no expiry extension
or transition authority. Only NoCompression is representable.

Each direction has at most64 nonempty4096-byte updates and256KiB across the whole
plan. Four independent stage reservations retain bootstrap/play/shutdown credit.
Current actual execution can charge only Auth and Shutdown: no cleanup-bound play
transition exists. Every admitted crypto attempt is charged before the native call
and reconciled with the SAME pair's cumulative actual usage afterward, including
failed attempts. Coalesced KEY-tail segments and later fragmented reads spend real
incoming update credit. Counter mismatch or exhausted stage credit closes custody;
failed charged work cannot be refunded. No handles, pair replacement, counter reset,
new provider, native symbol or deadline-refresh API was introduced.

`AdmissionBlocked::release` consumes sealed response custody, drops both Rust
response buffers/permits synchronously, and moves the existing BoundProfile into
ReleasedProfile. The same connection borrow, generation/attempt, original auth
deadline and cancellation remain binding. Checks surround cleanup, including a
post-drop cancellation check. No copied UUID/name/hash or mock can construct public
sealed custody. Evidence now holds that released profile with the same socket,
cipher pair and listener lease and checks profile/budget deadline correspondence.
A failure before complete transfer retains the existing close/cancel guard.

This is concrete local Rust-body release, **not** resolver/native helper/domain
cleanup. The HTTP implementation retains a process-global client and supplies no
independently reaped service helper or empty-domain capability. A reviewable parent
contract for such cleanup was requested during this task; none was supplied.
Admission stays QualificationIncomplete and test-only AuthCleanup stays uninhabited.

The legacy diagnostic constructor and ignored closed receiver retain their existing
10-second diagnostic lifetime and native quotas. They do not select the new staged
plan. The new planned source path is separately compiled/reviewed; previous M77/M78
fixture receipts do not qualify it. Reserved bootstrap/play work cannot run and the
existing test-only16-action ledger has not become production enforcement. No
10-second/64-update diagnostic bound has been relabeled gameplay readiness.

## Validation

Exact executed check results and feature qualification are recorded below before
publication. All compiler work uses Rust/Cargo1.99, at most two jobs and owned /tmp
targets; original test invocations use finite time bounds and two test threads.
The saved cache lacked locked HTTP dependencies; cargo fetch --locked populated
existing graph entries without modifying manifests/locks. No native stack was
installed. Source feature builds use installed explicit
`/workspace/tooling/openssl-3.5.9` (OPENSSL_DIR, OPENSSL_NO_VENDOR=1 and
IRONLEAF_OPENSSL_359_PREFIX); no system3.5.7 fallback is permitted.

Native feature build/link is source evidence only. No libcrypto call, TCP/TLS
fixture, account authentication, Minecraft/reference/game/server execution,
listener enablement, Docker/backend/host security change or Railway mutation ran.
The separately prepared M77 qualification matrix remains pinned to M77 and UNRUN
by this source task. Railway's old fork and all host gates remain with the parent.

## Next source and parent gates

Obtain the reviewed service-only helper lifetime/cleanup architecture contract;
then implement the consuming fresh auth-to-play transition, still carrying sealed
identity and physical socket/pair custody. It must switch to the already declared
whole deadline only after concrete cleanup, never revive expired Evidence, and
activate staged Bootstrap/Play/action limits without resetting cumulative counters.
Qualification owner must compile/review and qualify the exact resulting source pin.
Target runtime containment/descriptor ownership and interactive client gameplay
remain external gates. Source work alone cannot declare a complete playtest instance.

Provenance: original Rust and original finite fixtures authored against the existing
approved requirements and handoff, without inherited implementation, reference
execution, registry/asset import, additional dependencies or public publication.

Final supported results:

| Target | Executed original tests | Other validation |
| --- | ---: | --- |
| Ten-crate workspace |775 passed | fmt, all-target check, no-run link, all-target Clippy |
| Default native candidate |17 passed | fmt, all-target check, no-run link, all-target Clippy |
| Default cipher candidate |17 passed (four new policy regressions) | fmt, all-target check, link via test, all-target Clippy |
| Default auth candidate |38 passed; one compile-fail doc | fmt, all-target check, no-run link, all-target Clippy |
| Default service candidate |11 passed (three new release regressions); two compile-fail docs | fmt, all-target check, no-run link, all-target Clippy |
| Native candidate/native | **Runtime UNRUN** | all-target check, no-run link, all-target Clippy |
| Cipher candidate/native | **Runtime UNRUN** | all-target check, no-run link, all-target Clippy |
| Service candidate/http | **HTTP runtime UNRUN**; five compile-fail docs passed | all-target check, no-run link, all-target Clippy |
| Auth candidate/native-http, including ignored receiver | **Runtime UNRUN** | all-target check, no-run link, all-target Clippy |

Clippy used `-D warnings` with existing unsafe forbid and four denies unchanged.
No manifests/locks changed. Initial validation identified missing cached locked
openssl crates; locked fetch resolved it. One root formatting check caught a
multiline expression and rustfmt corrected it. Final checks passed. Independent
read-only source review found no actionable correctness defect and confirmed the
local-release, inert continuation and legacy-receiver limitations above.
Logs: `/tmp/ironleaf-m79-*.log`; owned target pointer:
`/tmp/ironleaf-m79-checks-root.txt`; cipher checks target:
`/tmp/ironleaf-m79-cipher-check`. Package SHA256SUMS include every changed source
and README plus the new cutover policy. These are source-only results of M79;
parent runtime receipts retain their original immutable pins.
