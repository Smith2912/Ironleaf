# M0 integration evidence

Candidate: the authored tree on rewrite/ironleaf-original-foundation-20261011.
Remote ancestry baseline: reviewed main 6b553ead0b476cd25d76955b0638b362c6035997.
First remote checkpoint: 4fc38ded80172e68c9f77f6c100f1fee6af960c0, tree
0c50c571c4d781ecd4dee9537762547fdb5ec2b9 matched the staged local tree exactly.
The later documentation checkpoint records post-publication synchronization.
Toolchain already installed: rustc 1.97.1 (8bab26f4f 2026-07-14), cargo 1.97.1.
No external dependencies or software were installed.

## Compile-only commands

Final integrated source on 2026-10-11 passed:

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets --offline -j 2
cargo test --workspace --no-run --offline -j 2
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings
```

Five local crates compiled. Thirty-one test functions were authored and their
test executables compiled/linked, but no test body executed. The vertical slice
test source connects actual wire, simulation and world implementations. Formatting
and clippy initially hit sandbox ancestor-access errors; authorized escalated
format/lint/compile checks succeeded. Early compile cache hard-link warnings did
not recur in final checks. Compilation/lints do not prove test assertions or
runtime behavior. No server, oracle, client, automated join or gameplay ran.

## Review and preservation

Integration reviewed all new Rust source and test source. Wire reviewed internal
envelope validation; world reviewed simulation/inventory and internal envelope
atomicity/order; simulation reviewed world coordinates, bounds and snapshots.
No blocking interface finding remained. World test unwrap calls were corrected
before final lint compilation. Read-only reviewers noted the internal envelope
states cover only 0..=i32::MAX; the limitation is documented. Per-command atomicity
is distinct from whole-batch rollback. Sparse BTreeMap allocation and snapshot
cloning retain Rust allocator exhaustion behavior, despite logical policy caps.

Existing integration checkout had three modified Pumpkin storage paths. Only
Git metadata/status and governance were inspected; no old source was copied,
changed, staged or committed. The blank rewrite workspace imports no old source.
Remote publication uses a new tree with reviewed-main ancestry and updates only
the isolated rewrite branch. Removing all inherited runtime/build/deployment
files from that tree is intentional; old behavior is retained on old branches,
not ported into this library. No Railway or main change is authorized here.

Only project text, source, Cargo metadata, license and retained governance are
eligible for publication. No target binaries, machine logs, credentials, runtime
worlds, extracted assets, decompiled references or third-party implementations.
No open PR was returned by the repository query during preparation. Human opens
any PR using PR_DRAFT.md; this non-runnable library milestone has no player-visible
surface requiring a capture. Future gameplay slices require user play testing.

## Remaining acceptance and next task

No Minecraft version supported; 26.3 wire schemas and protocol number unresolved.
The official release article establishes the release label only. See
JAVA_26_3_DOSSIER.md and COMPLETENESS.md. Next authorized milestone: obtain cited
release-specific handshake/status packet contracts, then independently implement
that bounded session slice. Keep unknown facts blocked rather than guessing IDs.
Runtime acceptance stays with the user after a runnable candidate exists.

## M1 experimental session and queued restore evidence

On 2026-10-11, the same four-team arrangement completed a schema-parameterized
handshake/status session, atomic resident snapshot restore, bounded command FIFO,
and an integrated decoded-command/restore slice. Java 26.3 remains unsupported.
Official release metadata identifies the release and artifact descriptors but
does not supply a protocol number. Historical public protocol documents informed
the experimental field layout; their applicability to 26.3 is unverified.

Final formatting, workspace/all-target check, test compilation/linking with
`--no-run`, and clippy with warnings denied all passed using the commands above.
`CARGO_INCREMENTAL=0` and two build jobs bounded build concurrency. Six crates and
50 authored test functions compiled; none executed. No external dependencies,
downloads of game artifacts, software installs, servers or automated joins.

World reviewed the simulation FIFO, simulation reviewed session transitions and
schema validation, and protocol reviewed snapshot restore. Integration reviewed
all changed source and test source. Its status-response allocation finding was
fixed: a count-only JSON pass checks string, frame body and frame prefix budgets
before allocation; phase changes occur only after output construction succeeds.
No blocking source-review finding remains. Logical world bounds still do not
turn BTreeMap allocator exhaustion into a recoverable error.

Strict protocol matching, status player-count validation, disabled login and
unsupported release profiles are explicit independent policies, not verified
Minecraft behavior. This milestone supplies no sockets, compression,
authentication, persistence format, Minecraft registries or gameplay rules.
Next bounded task: independently design versioned snapshot serialization from
public format requirements while continuing release-specific schema research.

## M2 internal codec and metadata evidence

On 2026-10-11, original snapshot v1 encode/decode and integration's atomic
decode/restore boundary were source reviewed. World reviewed integration;
simulation and protocol reviewed codec bounds/order; protocol reviewed the
separate ReleaseIdentity API. Lead inspected changed source and test source.
No blocking source-review finding remained. Decoder tuple storage exceeds the
encoded entry width, bounded separately by entry cap; resident BTreeMap OOM
behavior remains a caveat. No claim of crash consistency or vanilla storage.

Final commands listed above all passed with CARGO_INCREMENTAL=0, offline and
two jobs. Six crates and 60 authored test functions compiled/linked, none ran.
Ten M2 test bodies cover codec corruption/limits/extrema, integrated restore
failure/state flow, and metadata identity without enabling release support.
No software installs, external dependencies or game artifact downloads.

Owner-authorized metadata reading independently verified the existing official
archive SHA-1/size against a fresh official descriptor and read only version.json
in bounded in-memory ZIP streams. Protocol 777/world version 5023 established;
packet schemas unresolved. Exact hashes are in JAVA_26_3_DOSSIER.md. No Java,
server, oracle, gameplay, automated joins, or test executable was launched.

Next bounded task: original NBT parsing from cited public format contracts with
explicit type, depth, byte and collection budgets, while obtaining the missing
release-specific handshake/status facts. User owns later runtime acceptance.

## M3 borrowed structural NBT evidence

On 2026-10-11, seven crates and 72 authored test functions compiled/linked with
the compile-only commands above. Formatting, workspace/all-target check and
clippy with warnings denied passed, offline with two jobs and incremental builds
disabled. No test body, server, client, oracle or gameplay program executed.
Twelve M3 test bodies cover all payload tag widths, root modes, raw names/text,
all truncated prefixes, reader rollback, signed lengths including i32::MIN,
permissive huge counts, tag/collection/string bounds, hard depth 64/65, nested
lists, duplicate names and internal framing's partial/complete error boundary.

World authored the parser; simulation authored independent synthetic fixtures
and reviewed limits; protocol reviewed format-policy/evidence scope. World
reviewed framed integration. Lead reviewed new source, tests and Cargo boundary;
no blocking source-review issue remained. New parser depends on authored wire
only, borrows all output and performs zero heap allocations. Its recursive stack
depth is capped at 64; stack bytes or runtime timing were not measured.

parse_reader leaves the caller position unchanged on any error. parse_prefix
accepts trailing bytes but caps the whole supplied input; parse_exact rejects
trailing bytes. Internal frame ID 1 uses exact payload parsing and supplies no
Minecraft packet mapping or mutation authority. See NBT_CONTRACT.md for deliberate
negative-count/empty-list policy differences and named/unnamed root modes.
Opaque text success validates no UTF-8/modified-UTF-8 encoding or release schema.
No decompression, Anvil reader, durability or owned tree is present.

Research still leaves Java 26.3 handshake/status packet schemas unresolved;
official protocol 777 identity does not resolve support. Existing fork status
was rechecked: its branch and three modified storage paths remain preserved.
Main/wave04 and Railway stay outside rewrite mutation scope; no agent PR opening.

Next bounded task: typed borrowed NBT payload views and explicit modified UTF-8
validation from public encoding contracts, with byte/unit budgets and compile-only
source cases; continue release-specific packet evidence. Runtime acceptance stays
with the human owner, and unproven release profiles remain disabled.

## M4 typed views and encoded units evidence

On 2026-10-11 the final M4 candidate passed the commands above: formatting,
workspace/all-target compilation, test linking with --no-run, and clippy with
warnings denied. Seven crates and 91 test functions compiled; none executed.
Offline two-job builds used CARGO_INCREMENTAL=0. No new dependencies or installs.

Nineteen M4 test bodies describe signed values/array extrema, preserved float
bits, lazy container order, raw duplicates and lookup, borrowed views, limits,
Reader rollback, UTF-16 code-unit boundaries, canonical/noncanonical groups,
NUL, paired/unpaired surrogates, malformed/truncated input, prefixed fields,
and actual typed internal frame/text composition. Test assertions remain unproved
at runtime. Canonical unit validation is not well-formed UTF-16 validation;
scalar iteration reports unpaired surrogates, without replacement or String.

World authored typed views; simulation authored text validation and Reader helper;
protocol checked public encoding evidence and both implementations. World reviewed
text/integration; simulation reviewed views; lead reviewed every changed source
and test plus cross-package contracts. No blocking source finding remained. A
minor misleading UTF-16-validity comment was corrected before final compilation.
Full structural validation precedes private containers; public ParsedRoot metadata
cannot bypass that boundary. Raw name equality remains separate from unit equality.
Production parser/view/text operations perform zero heap allocations. Repeated
lookups/rescans are caller-driven work, not a cumulative CPU quota.

Canonical and DataInputCompatible modes have documented policies and body-relative
errors. Compatible acceptance follows public API group rules, not a tested Java
runtime or release decoder. Structural strings remain raw unless the caller
explicitly validates. Root modes, ILCS snapshots and internal frame ID 1 remain
separate from Minecraft format/packet claims. No server, client, oracle, gameplay,
automated join or test executable ran; no game archive/data/source was imported.

Next bounded task: canonical modified UTF-8 output into caller-owned buffers,
with size preflight, byte/unit limits and unchanged buffers on failure; a small
paired NBT write slice can then reuse these contracts. Continue release-specific
handshake/status evidence. Java 26.3 resolvers remain disabled, and human-owned
runtime acceptance remains pending.

## M5 paired write and restoration evidence

On 2026-10-11 final M5 source passed cargo fmt --all -- --check,
cargo check --workspace --all-targets --offline -j 2,
cargo test --workspace --no-run --offline -j 2, and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings.
CARGO_INCREMENTAL=0 bounded offline builds used installed tools, no installs.
Eight crates and 111 test functions compiled/linked; no test executable ran.
Twenty new bodies cover canonical text vectors/unit roundtrips and normalization,
65535/65536 prefix boundaries, writer rollback/tails, exact record sizes, both
root modes, typed inspection, reordered fields, strict schema failures, ranges,
truncations/counts/order/limits and actual record/frame/restore/queue composition.
Assertions remain unexecuted and therefore unverified.

Four teams source-reviewed changed implementation and contracts. Simulation and
protocol independently reviewed writer budgets/rollback; world and lead reviewed
text/integration; protocol also reviewed the integration test source. A duplicate
root-field fixture byte offset was corrected (42, not 40). Initial compilation
caught lead integration fixtures using snapshot instead of snapshot_chunk and
Result handling instead of its Option return; corrected to ok_or/Some. Final
compile passed after these source fixes, with no blocking finding left open.

Text/record writers allocate no heap and preflight every returned error before
any output mutation. Record reader structurally validates before schema inspection,
checks the actual list count before fallible Vec reservation, then validates every
entry before returning a snapshot. Atomic restoration is the existing store
contract; its BTreeMap allocator can still abort on out-of-memory and is not a
recoverable allocation-error guarantee. Named fields compare exact raw bytes.
Record reserialization normalizes field order; compatible text reencoding
normalizes noncanonical groups. Neither claims byte identity for normalized input.

No native persistence, compression, Anvil storage, vanilla packet schema,
server/client/oracle/gameplay/automated join, performance result or runtime parity
has been produced. Java26.3 profile still fails closed. Next deliverable is bounded
host persistence of the exact original named record, then a small edit/event/
checkpoint application slice; owner performs runtime acceptance.

## M6 host persistence and edit/checkpoint evidence

On 2026-10-11 final M6 Rust source passed cargo fmt --all -- --check,
cargo check --workspace --all-targets --offline -j 2,
cargo test --workspace --no-run --offline -j 2, and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings.
CARGO_INCREMENTAL=0, installed Windows Rust and two offline jobs were used.
Eight crates and 127 Windows-enabled test functions compiled/linked. 128 test
functions are authored; the Unix-only symlink fixture and directory-sync path
were source-reviewed but not compiled for Unix. No test executable ran and no
filesystem fixture operation executed. No installs or new dependencies.

Seventeen new source bodies describe pure envelope bounds, both generations,
exclusive/stale locks, commit/read/reopen, corrupted/oversized/wrong-coordinate
record preservation, leftover temps/nonregular paths, Unix symlinks, initial
editor state, edits/conflicts/no-ops/world failures, wrong chunks, dirty ownership,
revision/tick/generation overflow, content-bound stale tokens, visibility versus
sync acknowledgement, and actual edit/checkpoint/reload coordination. Windows
compiles sixteen new bodies. Assertions and all filesystem behavior remain
unverified. No crash/fault-injection process or automated scenario executed.

Four teams independently reviewed changed implementation and connected fixtures.
World owns host; simulation owns editor; protocol reviews primary API contracts
and all changed source; lead owns checkpoint integration and final validation.
No blocking source finding remains. Review narrowed an overbroad rename-failure
claim: before rename invocation failures preserve target; TargetRename errors
can have uncertain visibility on some filesystems and require manual inspection.
The synchronous coordinator leaves owner metadata/dirty unchanged on those errors;
future commits reread and compare validated generation rather than blindly repair.

Successful rename returns visible generation even when directory sync is uncertain.
Windows always reports DirectoryUnconfirmed here; Unix file-plus-directory API
sync success reports FileAndDirectorySynced without universal crashproof promises.
Only that acknowledgement clears the current editor's dirty flag. from_stored
starts clean relative to loaded bytes, not proof of their past durability.
Locks/temp remnants fail closed; Drop cleanup is best effort, close errors are
not observed, and hostile root writers/network filesystems are outside scope.
Byte/entry caps bound one record/operation; there is no aggregate disk quota or
I/O timeout. Existing snapshot/BTreeMap allocations still have abort-on-OOM scope.

No server/client/oracle/gameplay/automated join, Java release schema, vanilla-save
mapping, performance measurement or runtime compatibility evidence was produced.
Owner runtime acceptance is pending. Next is bounded host application lifecycle
with explicit load/edit/event/checkpoint/unload/dirty-discard policy and visible
operator errors; transport requires verified profiles, which remain disabled.

## M7 bounded lifecycle evidence

Final frozen M7 passed cargo fmt --all -- --check, cargo check --workspace
--all-targets --offline -j 2, cargo test --workspace --no-run --offline -j 2 and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings on Windows.
CARGO_INCREMENTAL=0, installed tools, no dependencies/installs. Eight crates;
134 authored tests, 133 Windows-enabled functions compiled/linked. No executable
or filesystem fixture ran; prior Unix-only branches remain source-review-only.

Six new fixture bodies connect explicit create/edit/stale-checkpoint/save/unload/
reload, NoResident, blocked finish ownership/lock retention, dirty unload refusal,
explicit discard without disk deletion/publication, resident rejection before I/O,
existing/corrupt preservation and zero editor-entry policy. Assertions are not
runtime evidence. World authored lifecycle; simulation independently authored
fixtures; protocol reviewed errors/custody/parity blockers; lead reviewed complete
source and wiring. Two fixture load-error shapes were reconciled with frozen direct
Host/Edit layers before final compilation; coordinator checkpoint errors retain
Checkpoint layering. No blocking finding remains.

Clippy reported a large inline FinishBlocked (216 bytes on this target). finish
has a scoped documented allow(clippy::result_large_err): returning the entire dirty
owner inline avoids adding allocation/failure on blocked shutdown and preserves the
frozen ownership API. Other clippy warnings remain denied. This is a size-style
exception, not suppressed parsing, allocation or state-safety evidence.

At most one resident exists; load/create cannot replace it, and RequireClean cannot
remove dirty state. DiscardDirty is explicit memory discard with report, never disk
cleanup. Dirty finish returns its entire owner, which caller must retain/resolve;
Drop/process termination cannot be made safe by must_use. Successful clean finish
transfers locked HostStore without I/O. M6 generation/durability/race/crash limits
remain. No Java26.3 profile, vanilla mapping, server or runtime claim is introduced.

M7 publishes independently. Continue directly into M8 bounded original operator
commands over lifecycle/edit/storage, parsing and reserving bounded outcomes before
execution, with no implicit discard and no application/test launch. The completeness
matrix now lists connection/login/configuration/play/worldgen and acceptance blockers.

## M8 connected operator application evidence

Final frozen M8 passed cargo fmt --all -- --check, cargo check --workspace
--all-targets --offline -j 2, cargo test --workspace --no-run --offline -j 2 and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings on Windows,
with CARGO_INCREMENTAL=0. Nine crates; 145 authored test functions, 144 enabled
for this target compiled/linked. The previous Unix-only fixture remains source-
review-only. No test executable, operator command, filesystem fixture, CLI,
server/client/oracle or automated join ran. No installs/external dependencies.
The documented finish-only size-style lint exception from M7 remains unchanged.

Eleven new bodies (five parser vectors, four runner fixtures, two connected input
fixtures) describe exact grammar and integer extrema/overflow/signs, byte/line/count
limits, CRLF/control/non-ASCII handling, blanks and large configured caps, complete
invalid-suffix rejection, ordered NoResident/dirty/capacity/conflict outcomes, explicit
checkpoint visibility/unload/discard/reload and caller-owned blocked finish recovery.
They compose real parser, lifecycle, simulation and persistence API source; none
executes. Allocation-failure rollback is reviewed from reservation placement, not
runtime fault injection. Assertions remain unverified.

World authored parser and reviewed runner; simulation authored runner/four fixture
bodies and reviewed parser; protocol reviewed all production/shared types and eleven
fixtures; lead owned shared types/Cargo, independent parser vectors, raw-input
composition fixtures and final review/compilation. No blocking finding remains.
No whole-batch rollback is promised: input/command/reservation rejection occurs
before actions, while accepted batches continue serially after per-command errors.
Host failure/durability distinctions and explicit dirty-discard policy are preserved.
Lifecycle is always borrowed by the application, never consumed or automatically
finished. A separate caller finish operation must retain a blocked owner.

The nine-crate original slice now has a concrete operator input -> ordered world
edit/event -> checkpoint -> explicit unload/reload boundary. It remains library-
only, with no Java packet/registry/worldgen/vanilla-save mapping or runnable server.
No correctness/performance/crash-recovery/compatibility claim follows from compilation.
Full end-to-end Java connection/login/configuration/play/worldgen and acceptance
blockers are visible in COMPLETENESS.md. Release profiles remain disabled.

M7 was separately reviewed, compiled and published before M8 began. Next precise
M9 is a bounded two-chunk session with aggregate/per-chunk capacity, ordered
cross-boundary edit routing, per-chunk revision/generation/dirty ownership, explicit
load/unload and independent checkpoint reports. Earlier visible saves remain if a
later save fails; no filesystem-wide transaction or implicit dirty eviction.
Continue four teams, source review, compile-only checks and isolated publication.

## M9 compile-only evidence - 2026-10-11

Final candidate passed cargo fmt --all -- --check, cargo check --workspace --all-targets --offline -j 2, cargo test --workspace --no-run --offline -j 2 and cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings with CARGO_INCREMENTAL=0 on Windows. Nine crates,153 authored test functions,152 enabled and compiled/linked;one existing Unix-only fixture remains source-review-only. Eight new session/frame fixture bodies are unexecuted. No filesystem fixture, operator command, gameplay, server/client/oracle, automated join or install ran. Review found and corrected one fixture pattern-expression syntax error during compile checking; no remaining compiler/clippy finding. World/simulation cross-review, protocol independently reviews production/eight fixtures and lead reviews/wires/checks final tree. Finish-only result_large_err exception returns full dirty owner without allocation. No correctness/performance/durability/parity claim follows from compilation. M9 is published separately before M10 point-motion integration. Source-access blockers and lawful evidence paths are documented in PACKET_EVIDENCE_LEDGER/WORLDGEN_REQUIREMENTS.

## M10 compile-only evidence - 2026-10-11

Final candidate passed cargo fmt --all -- --check, cargo check --workspace
--all-targets --offline -j 2, cargo test --workspace --no-run --offline -j 2 and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings, with
CARGO_INCREMENTAL=0 on Windows. Nine crates,165 authored test functions,164
Windows-enabled compile/link; one existing Unix-only fixture is source-review-only.
Eight new pure movement and four resident-session fixtures are unexecuted.
No test executable, filesystem fixture, server/client/oracle, automated join,
operator command, install or dependency/deployment action ran.

Simulation authored point movement and pure fixtures; world authored connected
fixtures. They cross-reviewed each other. Protocol independently reviewed production,
wrapper and fixture source plus evidence limits; lead reviewed/wired/checks final tree.
No remaining source/compile/clippy blocker. Movement is allocation-free and bounded
by caller distance/query policy; caller callbacks have their own cost/side effects.
All returned errors preserve actor position, but callback effects are not rolled back.
The readonly session wrapper does no I/O, world edit, checkpoint or logical step.
Assertions remain unverified; no performance, physics or Java compatibility proof.

M9 was separately published and exact remote SHA verified before M10. Next narrow
Java handshake/status slice needs permitted bounded pinned field schemas and
malformed/sequencing policy review, with runtime acceptance separately pending.
PACKET_EVIDENCE_LEDGER documents source retrieval, bytecode/data-derived provenance,
stale counts and missing payload facts. No generated data/code is vendored and no
release profile is enabled. Worldgen/data rights and full gameplay remain unresolved.

## M11 compile-only evidence - 2026-10-11

Final candidate passed cargo fmt --all -- --check, cargo check --workspace
--all-targets --offline -j 2, cargo test --workspace --no-run --offline -j 2 and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings, with
CARGO_INCREMENTAL=0 on Windows. Nine crates,173 authored test functions,172
Windows-enabled compile/link; one existing Unix-only fixture remains source-reviewed.
Eight new authored candidate vectors compiled/linked and never executed.
No test executable, filesystem fixture, operator action, gameplay, server/client,
oracle, automated join, install, dependency or deployment action ran.

Lead authored candidate and private transfer handling; simulation authored eight
independent source vectors and reviewed production. World independently reviewed
constructor, JSON sizing/reservations, error/phase custody, dependency isolation and
fixtures. Protocol reviewed layouts/evidence/policies, candidate and fixtures. Final
source review found no blocker. No compiler/clippy errors. Authored vectors cover
literal handshake/request, coalesced one-frame consumption, port/signedtime extrema,
fragmented/complete-malformed input, explicit login/transfer/protocol/ordering policy,
BMP/supplementary UTF-16 and UTF-8 caps, trailing/negative lengths, escaped JSON and
exact/one-short output/frame caps, exact/one-over output unit caps and invalid counts.
No assertion, allocation-fault injection or interoperability claim follows from
compilation. Generic release/packet-profile constructors remain EvidenceRequired.

The candidate reuses original parser/status builders; source layouts were supplied
as bounded parent-authorized pinned reference facts, not vendored full JSON/data or
translated implementations. Prose-only string/frame caps lack secondary corroboration;
bytecode/data derivation, historical exposure and rights limits remain documented.
Pong echo and logical closure, strict match/order/malformed handling and original
JSON subset remain unverified application policies. No timestamp units/epoch inferred.
No sockets, compression/encryption, legacy ping, login/transfer/config/play/worldgen
are implemented. Prepared source and candidate agree; user acceptance remains absent.
M11 follows separately published M10. Next precise Java milestone is bounded stream
accumulation/output ownership and backpressure around this one-frame parser, keeping
transport/runtime acceptance and broader release evidence separate.

## M12 compile-only evidence - 2026-10-11

Final candidate passed cargo fmt --all -- --check, cargo check --workspace
--all-targets --offline -j 2, cargo test --workspace --no-run --offline -j 2 and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings with
CARGO_INCREMENTAL=0 on Windows. Nine crates,183 authored test functions,182
Windows-enabled compile/link; one existing Unix-only fixture remains source-only.
Ten new stream fixture bodies compiled and never ran. No socket, server/client,
oracle, tests, filesystem scenarios, operator actions, installs or deployments.

World authored stream/contracts; simulation authored ten independent fixture bodies
and reviewed production; protocol independently reviewed source/fixtures and mapped
login/configuration/play evidence; lead authored Clone/module wiring and reviewed
final ownership/EOF/budget paths. No remaining compiler/clippy/source blocker.
Fixtures describe fragment/coalescence, admission/work bounds, staged backpressure,
retained partial-ack credit, front-only output ownership, normal/truncated EOF,
full-incomplete/oversized/malformed fatal close and explicit transport abort. None
is captured traffic or runtime evidence. Allocations are fallibly reserved and
logical retained lengths bounded; no exact allocator/global CPU quota claimed.

Per-frame accepted effects survive a later fatal error. Fatal closure discards owned
queues; externally acknowledged bytes cannot roll back. Normal EOF/pong drains queued
output. Zero budgets defer parsing/EOF and backpressure may regenerate bounded output
without committing it. These are original policies, not verified Minecraft semantics.
Broad profiles/login/config/play remain disabled. JAVA_CONNECTION_ROADMAP identifies
finite packet, auth/crypto/service/compression and registry/data gates in parallel.
M12 is separately published before M13 socket-free callback-driver integration.

## M13 compile-only evidence - 2026-10-11

Final candidate passed cargo fmt --all -- --check, cargo check --workspace
--all-targets --offline -j 2, cargo test --workspace --no-run --offline -j 2 and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings with
CARGO_INCREMENTAL=0 on Windows. Nine crates,193 authored test functions,192
Windows-enabled compile/link; one existing Unix-only fixture remains source-only.
Ten new scripted driver fixture bodies compiled and never executed; no callback,
socket, server/client, oracle, filesystem scenario, test, operator action, install,
dependency or deployment ran. M12 was separately published and exact SHA verified
before M13 began. No remaining compiler/clippy/source blocker.

World authored driver/contracts; simulation authored ten scripts and reviewed
production; protocol independently reviewed driver/docs/fixtures and connection
gates; lead wired module and reviewed final read/process/write/counter ownership.
Source fixtures cover scratch/admission caps, fragment/coalescence, partial front
writes/no duplicate bytes, shared process credits, independent operation/byte caps,
Pending one-attempt directions, no reads under backpressure, clean/truncated EOF,
invalid counts/zero writes/errors with prior acknowledged effects, and no I/O after
closure. Callback implementations and assertions are authored source only, not
external traffic or runtime evidence. No physical/network acknowledgement inferred.

All processing credits are subtractively shared across loops. Read scratch is
initialized and offered spans clamped; actual positive write counts advance only
front offsets. Pending blocks a direction until the next drive; other bounded
progress remains possible. Callback errors abort owned buffers and retain only
valid reported counts, without rollback of external side effects. Nonblocking
callbacks, deadlines, repeated drives and connection admission remain caller duties.
Logical limits do not establish exact allocator/global CPU/time/heap quotas.

Candidate state remains opt-in and broad release profiles fail closed. No
login/transfer/authentication/compression/encryption/configuration/play/registry
mapping or OS transport implemented. JAVA_CONNECTION_ROADMAP provides the concrete
parallel schema/security/lawful-data path. Next bounded connection-owner scheduling
is separate from later authorized socket integration and user acceptance. Existing
derived-reference/provenance/rights caveats and original stream policies remain.

## M14 compile-only evidence - 2026-10-11

Formatting, offline workspace all-target check, test-source linking with --no-run,
and clippy with warnings denied passed on installed Windows Rust1.97.1 using two
jobs and CARGO_INCREMENTAL=0. Nine crates,203 authored test functions,202 enabled
on Windows; the existing Unix-only fixture remains source-reviewed only. Ten new
manager fixture bodies compiled; none executed. Four-team source reviews covered
production, cancellation seam and all new fixtures with no remaining blocker.

Aggregate reservations/transient accounting, admission ownership, stale handles,
sparse/full-cycle cursor rotation, global/local credits, pending suppression,
drain/cancel/explicit retirement, event capacity and arithmetic preflight are
original policies described in M14_CONNECTIONS and its review. Logical lengths
are bounded; physical allocator/transport memory and callback cost are excluded.
No callback, tests, sockets, server, auth request, credentials, game/oracle, install,
new dependency, Railway change or deployment. Fairness/liveness remain design and
source claims, unverified at runtime. M14 is separately published before M15 login
codecs; online authentication/security remains blocked rather than bypassed.

## M15 compile-only evidence - 2026-10-11

Final formatting/check, offline workspace all-target compilation, test-source
linking with --no-run and clippy with warnings denied passed using installed
Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Nine crates,217 authored test
functions,216 Windows-enabled; one existing Unix-only fixture remains source-only.
Eleven codec and three gate fixture bodies compiled and never executed. Initial
compile found a fixture temporary borrow; corrected with a named local. Clippy
flagged the fixed-array Finished variant; a scoped documented allowance retains
allocation-free sixteen-property decoding rather than adding heap indirection.
No remaining compiler/clippy or four-team source-review blocker.

Literal vectors cover eleven directional layouts, UUID/field order, mandatory
session UUID, Boolean canonicalization, optional/rest distinction, negative and
bounded lengths, UTF8/UTF16, property/string/cookie bounds, exact/trailing payloads
and original policy preflight. Gate fixtures cover untrusted hello->blocked,
malformed/unexpected preservation and explicit terminal close. Allocation failure,
modern authentication/security ordering and every platform remain unverified.
No fixture, test, crypto/callback, HTTP/auth request, secret/credential generation,
socket/server/client/oracle/gameplay/filesystem scenario executed. No software,
dependency, deployment, Railway change, main merge or agent-opened PR.

M14 was separately published and verified before M15. Parent-relayed schema and
metadata/historical crypto facts retain custody and modern uncertainty labels in
M15_LOGIN_EVIDENCE; no desktop lookup or import. Existing status transport rejects
login; the pure gate stops at AuthenticationBlocked with no bypass/success method.
Codec fields do not enable authenticated login, negotiated compression/encryption,
configuration/play, or a broad Java26.3 profile. Runtime fairness/liveness and
compatibility remain user-owned unverified gates.

## M16 compile-only evidence - 2026-10-11

Final cargo fmt/check, offline all-target workspace compilation, --no-run test-source
linking and clippy with warnings denied passed using installed Windows Rust1.97.1,
two jobs and CARGO_INCREMENTAL=0. Nine crates,229 authored test functions,228 Windows
enabled; the existing Unix-only fixture remains source-reviewed only. Five numeric,
five original terrain and two editor/edit/movement source fixtures compiled and
never executed. Independent production/fixture reviews found no remaining blocker,
including hand-derived signed-low nextLong arithmetic and origin terrain heights.
No helper calculations, Java oracle, game/server/client/test/callback execution,
filesystem scenario, auth/crypto request, credential, install or deployment.

JavaSE25 public Random/Math/JLS pages were researched, including illustrative API
algorithm snippets, without linked implementation/data imports. Exact numeric
scope and original draw rollback policies remain distinct from unverified game
PRNG family/seed/call order. Terrain mix, height/range/opaque-state policies are
original internal behavior rather than vanilla noise/biomes/structures/lighting.
Generation stages canonical output with bounded samples/draws/entries and fallible
actual-size reservation; generated editor bounds precede construction. Existing
BTreeMap infallible OOM remains a separate limitation. Runtime numerical/world/
physics compatibility and performance remain unverified. M17 provider source is
being authored separately and is not exported or published in M16.

## M17 compile-only evidence - 2026-10-11

Final formatting/check, offline all-target workspace compilation, test-source linking with --no-run and clippy with warnings denied passed on installed Windows Rust1.97.1 with two jobs and CARGO_INCREMENTAL=0. Nine crates,239 authored test functions,238 Windows-enabled; one existing Unix-only fixture remains source-only. Six resident-generation and four pure auth fixture bodies compiled and never executed. Independent production/fixture reviews found no required correction. No provider/callback/test/runtime/game/server/client/Java/oracle/auth/crypto/HTTP or filesystem scenario execution; no installs, new dependencies, credentials, deployment, main merge or agent-opened PR.

Generation/session limits, explicit dirty custody and exact provider response correlation remain original policies. Compile/source review proves neither vanilla terrain, numeric/runtime parity, fairness, persistence durability nor authenticated identity. Login remains blocked, and no real provider or runnable game server is supplied. M16 was separately published before M17.

## M18 compile-only evidence - 2026-10-11

Final cargo fmt/check, offline workspace all-target compilation, --no-run fixture
linking and clippy with warnings denied passed using installed Windows Rust1.97.1,
two jobs and CARGO_INCREMENTAL=0. Nine crates,253 authored test functions,
252 Windows-enabled; the existing Unix-only body remains source-only. Nine
scheduler and five resident-command/frame fixture bodies compiled and never ran.
Independent production and fixture source reviews found no required correction.

Source fixtures cover constructor/finish owner recovery, duplicate/backpressure,
foreign and stale tokens, budget preflight versus charged failures, staged entry
limits, competing commits and host corruption, explicit lifecycle invalidation,
collision/edit/checkpoint custody, whole-step queue rejection, ordered individual
outcomes, empty/unloaded steps and original frame admission. Bounded host/allocator
work remains outside generation draw credits. No fairness, wall-time, recoverable
BTreeMap OOM, crash durability or vanilla compatibility proof follows.

No tests, helpers, callbacks, provider/auth/crypto/HTTP, threads, sockets, servers,
clients, Java/oracle/gameplay or filesystem scenarios executed. No installs, new
dependencies, credentials, deployment, main merge or agent-opened PR. Original
terrain stays distinct from vanilla and LoginGate remains blocked. Current safe
work requires no new user answer; DEVELOPMENT_BLOCKERS records concrete future
owner inputs and developer research gates separately.

## M19 compile-only evidence - 2026-10-11

Final formatting/check, offline all-target compilation, --no-run fixture linking and clippy with warnings denied passed on installed Windows Rust1.97.1 with two jobs and CARGO_INCREMENTAL=0. Nine crates,259 authored test functions,258 Windows-enabled; one existing Unix-only fixture remains source-only. Six independent actor fixture bodies compiled and never executed. Source reviews found no required correction. Scoped move_actor argument and inline admission-error allowances preserve explicit policy/custody boundaries; no broad lint relaxation.

Admission/retirement/handle/revision/inventory/loaded-world motion assertions are source evidence only. Counter exhaustion, allocation failure, runtime physics, persistence, permissions and release interoperability remain unverified. No tests, helpers, callbacks, filesystem scenarios, runtime, network/auth/crypto/HTTP, servers/clients/oracles/gameplay, installs, new dependencies, credentials or deployment. M20 source remains unexported and its fixtures outside Cargo discovery until this milestone is separately published.

## M20 compile-only evidence - 2026-10-11

Final formatting/check, offline all-target workspace compilation, --no-run fixture linking and clippy with warnings denied passed on installed Windows Rust1.97.1 with two jobs and CARGO_INCREMENTAL=0. Nine crates,270 authored test functions,269 Windows-enabled; the existing Unix-only body remains source-only. Nine intent-dispatch and two original-frame source fixture bodies compiled and never executed. Independent source reviews found no required correction. M19 separately published and exact remote identity verified before M20 fixture promotion/export.

Source assertions cover fixed operation fields/full bounds, generated collision/inventory conservation, revision dependencies/stale/foreign handles, whole-work/batch/overflow rejection, consumed individual errors without refunds, queued cancellation, unavailable/query/distance failures, host-only binding and one-frame acknowledgement/backpressure. Private sequence exhaustion, allocation faults, liveness, physical-memory bounds and release behavior remain source-reviewed/unverified. Parsing establishes no identity or permission; queue admission does not establish actor success. No tests/helpers/callbacks/filesystem scenarios, runtime/network/auth/crypto/HTTP, servers/clients/oracles/gameplay, installs/dependencies/credentials/deployment, merges or agent-opened PR.

## M21 compile-only evidence - 2026-10-11

Formatting/check, offline two-job all-target compilation, fixture linking with --no-run and Clippy with warnings denied passed on installed Windows Rust1.97.1 with CARGO_INCREMENTAL=0. Nine crates,284 authored test functions,283 Windows-enabled; the existing Unix-only body remains source-reviewed only. Four storage, six actor-owner and four coordinator new bodies compiled and never executed. Independent production/fixture source reviews found no remaining correction.

Logical stale/foreign token checks precede coordinated I/O; per-record host caps/encoding allocations/I/O remain fallible. Receipts expose earlier visibility, dirty retention and NotAttempted records. Unknown rename visibility requires inspection. No tests/helpers/callbacks/filesystem scenarios/runtime/auth/crypto/HTTP/servers/clients/oracles/gameplay executed. No installs, external dependencies, credentials, Railway change, main merge or PR opening. Added existing original internal wire path dependency only. Runtime durability, crash consistency and Java26.3/Bedrock compatibility remain unverified.

## M22 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, --no-run fixture linking and Clippy with warnings denied passed on installed Windows Rust1.97.1 with two jobs and CARGO_INCREMENTAL=0. Nine crates,298 authored test functions,297 Windows-enabled; one existing Unix-only body remains source-only. Four binding, eight bound-dispatch and two frame new bodies compiled and never executed. Independent production and fixture source reviews found no required correction.

Revocation/reconnect/foreign registry/restored-owner/retired-slot checks are prospective source assertions. Accepted failures consume intent and conservative credits; whole rejection preserves queue/state. Synchronous immutable registry borrowing requires host revocation before advance; no concurrent interruption, timing or network-auth guarantee. No tests/helpers/callbacks/filesystem scenarios/runtime/network/auth/crypto/HTTP/server/client/oracle/gameplay execution, installs, dependencies, credentials, Railway changes, merges or PR opening. Java26.3/Bedrock behavior and actual online authority remain unverified; LoginGate stays blocked.

## M23 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, fixture linking with --no-run and Clippy with warnings denied passed on installed Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Actual cargo build --offline -p ironleaf-status-host -j2 also passed. Ten workspace crates,306 authored test functions,305 Windows-enabled; one existing Unix-only body remains source-reviewed only. Three launch-policy, two pure syscall-mapping and three scripted connected-status fixture bodies compiled and never executed. Independent root/world/simulation/protocol source and fixture reviews found no remaining correction after fixing config free-function calls.

The local debug executable target/debug/ironleaf-status-host.exe is324608 bytes, SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0. Size/hash inspection is not launch evidence and the artifact is not committed or released. Existing internal Java/wire path dependencies only, no downloaded/new external packages. No tests, callbacks, helpers, sockets/binds/connections, runtime/server/client/oracle/gameplay/auth/crypto/HTTP or filesystem scenarios executed; no credentials, installs, Railway changes, main merge or PR opening. OS nonblocking behaviour, deadline/shutdown/port/client acceptance and Java26.3/Bedrock compatibility remain unverified.

## M24 design-only review evidence - 2026-10-11

Original recovery proposal independently reviewed by root/protocol/simulation against world-authored design and existing M21 boundaries. No remaining correction after replacing ambiguous rename/no-clobber publication with proposed direct create_new final plan/mark paths and retained partial InvalidEvidence. Exact raw identity/current missing APIs/Windows directory capability/retention and replay gates are explicit. No Rust source/dependencies/fixtures/runtime/filesystem behavior changed; M23 compile/build evidence remains applicable to unchanged code. No compiler/tests/socket/FS scenario/runtime/credentials/install/Railway/merge/PR operation for this milestone. Documentation diff whitespace check passed before publication.

## M25 compile-only evidence - 2026-10-11

Formatting/check, offline all-target workspace compilation, fixture linking with --no-run and Clippy with warnings denied passed using installed Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Ten crates,319 authored test functions,318 Windows-enabled and one existing Unix-only body source-reviewed. Five journal, six planner and two receipt-bridge new bodies compiled and never ran. Root/world/simulation/protocol reviewed production and all thirteen new bodies; no remaining correction. Clippy required eliding a private redundant scan_mark lifetime, followed by repeat compile/link/lint checks.

Structural/count/order/aggregate scanning precedes descriptor reservation. Complete body validation uses existing bounded temporary allocations; logical caps do not guarantee total heap or cumulative CPU deadlines. Exact raw matching is distinct from generation/receipt metadata. Every planner outcome flags the absent filesystem adapter and blocks loading even when caller capability/acknowledgement labels are positive. Receipt integration can add directory uncertainty but cannot manufacture acknowledgements.

M23 source diff is empty and target/debug/ironleaf-status-host.exe retains SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0; it remains unrun. No tests/helpers/callbacks/providers/filesystem scenarios/sockets/runtime/server/client/oracle/gameplay/auth/crypto/HTTP executed. No installs, external dependencies, credentials, Railway changes, merges or agent-opened PR. Runtime correctness, recovery durability and Java26.3/Bedrock behavior remain unverified.

## M26 compile-only evidence - 2026-10-11

Formatting/check, offline all-target workspace compilation, fixture linking with --no-run and Clippy with warnings denied passed on installed Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Ten crates,324 authored test functions,323 Windows-enabled plus one existing Unix-only source body. Five new observation fixture bodies compiled and never executed. Root/world/protocol/simulation source review covered production, fixtures and contracts with no remaining correction. A fixture's explicit non-Drop drop was replaced by a lexical scope returning both retained report and expected bytes, then compile/link/lint checks repeated successfully.

M26 adapter I/O and all prospective filesystem helpers/scenarios remain unexecuted. Bounds cover admitted operations, reserved cap-plus-one bytes and finite authored File::read attempts including Interrupted; OS latency, path races, physical heap bounds, crash qualification and runtime correctness are unverified. Captures retain malformed raw bytes or incomplete failure prefixes. Exact same-session rechecks never establish codec validity or recovery rights. Unsupported publication capability does not upgrade M25 acknowledgements or remove loading blocks.

M23 source is unchanged and its existing324608-byte binary retains SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0, never launched. No tests/helpers/callbacks/providers/runtime/network/auth/crypto/HTTP/server/client/oracle/gameplay/adapter I/O executed. No installs, external dependencies, credentials, Railway actions, main merge or agent-opened PR. Next gameplay/neighbor work is a reviewed proposal only; authentication and vanilla parity remain unverified.

## M27 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, fixture linking with --no-run and Clippy with warnings denied passed on installed Windows Rust1.97.1 with two jobs and CARGO_INCREMENTAL=0. Ten crates,332 authored bodies,331 Windows-enabled plus one existing Unix-only source body. Eight new connected interaction bodies compiled and never ran. Four-team production/fixture/contracts review found no remaining correction; scoped result_large_err allowances preserve constructor/finish owner custody inline.

Source fixtures cover changed-only fixed-order duplicate notices, whole fanout/coordinate/session rejection, bounded FIFO drain/credits/supported cells/boundary, unavailable neighbors, stale later CAS, generated terrain/dirty tokens/point motion and owner-returning failures/cancellation. Logical limits do not prove physical heap bounds, cycle termination, wall time or runtime correctness. M28 code is outside Cargo/Git until this milestone is separately published; its requirements are design only.

M23 source/existing executable remain unchanged and unrun, SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0. No tests/helpers/callbacks/FS scenarios/adapter I/O/runtime/network/auth/crypto/HTTP/server/client/oracle/gameplay executed. No installs, external dependencies, credentials, Railway changes, main merges or agent-opened PR. Authentication, vanilla parity and runtime durability remain unverified.

## M28 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, fixture linking with --no-run and Clippy with warnings denied passed on installed Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Ten crates,340 authored functions,339 Windows-enabled plus one existing Unix-only source body. Eight new bound-block bodies compiled and never ran. Four-team source/fixture/design review found no required correction. M27 was separately published and exact identity verified before M28 source/fixtures were promoted into Cargo.

Prospective assertions cover revoked/regranted/foreign tokens, retired actor/revision rejection, serial/mixed CAS index mapping, whole work/fanout/coordinate/session rejection, unavailable actor cells/negative routing/exact extreme reach, revoked support proposals and queue capacity/cancellation/empty policy. Private step exhaustion, allocation faults, total heap bounds and runtime behavior remain unproved. Rejected-call readonly admission queries are explicitly outside accepted-work charge accounting, with bounded pending count; no elapsed-time/cumulative CPU guarantee follows.

M23 source and324608-byte existing executable remain unchanged and unrun, SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0. Storage/recovery source unchanged from M26; capability remainsUnsupported and loading/recovery authority staysblocked. No tests/helpers/callbacks/FS scenarios/adapter I/O/runtime/network/auth/crypto/HTTP/server/client/oracle/gameplay executed. No installs, new external dependencies, credentials, Railway changes, main merge or agent-opened PR. Real auth, vanilla parity and runtime durability remain unverified.

## M29 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, --no-run fixture linking and Clippy with warnings denied passed with installed Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Ten crates,348 authored test bodies:347 Windows-enabled and one existing Unix-only body. Eight new pure in-memory bodies compiled, none ran. Four-team source/fixture/contracts review found no remaining correction. An initial unused-assignment fixture lint was corrected with an explicit caller-copy comparison, then checks repeated successfully.

M23 source and existing324608-byte executable remain unchanged and unrun, SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0. No query/provider/callback/helper/test/FS scenario/runtime/server/client/auth/HTTP/crypto executed. Storage/recovery capability remainsUnsupported; no installs, dependencies, credentials, Railway change, main merge or agent-opened PR. Fixed origin/ties/conservatism are original policy; runtime geometric acceptance, vanilla parity, real auth and durability remain unverified.

## M30 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, --no-run fixture linking and Clippy with warnings denied passed with installed Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Ten crates,356 authored test bodies:355 Windows-enabled and one existing Unix-only body. Eight new connected bodies compiled, never ran. Four-team final source/fixtures/contracts review found no required correction; no production/fixture behavioral change was needed after promotion. Scoped argument-count and large-error lint allowances document explicit trusted-owner inputs and inline rejected-proposal custody.

Literal source scenarios cover readonly3/4 selection/dirty-token preservation, changed CAS/seven notices/unchanged inventory, revoke/regrant custody, independent actor revision change, anchor/nearer geometry changes, mapped-empty stale-target CAS conflict, foreign owner/work gate, unknown mappings/residents/reach/inside/replaceability and notice-capacity retry charging fresh bounded reads. These assertions are unexecuted source, not observed acceptance. Logical work caps do not prove allocator fault handling, physical heap limits, CPU deadlines, ABA history or repeat-call termination.

M23 source/existing324608-byte executable remain unchanged and unrun, SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0. Storage/recovery source unchanged; capability remainsUnsupported and authority blocked. No geometry/fixture/helper/provider/FS scenario/runtime/auth/crypto/HTTP/server/client/oracle/gameplay executed. No installs, external dependencies, credentials, Railway changes, main merges or agent-opened PR. Real auth, vanilla selection/placement parity and runtime durability remain unverified.

## M31 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, --no-run fixture linking and warnings-denied Clippy passed on installed Windows Rust1.97.1, two jobs and CARGO_INCREMENTAL=0. Ten crates,368 authored bodies:367 Windows-enabled and one existing Unix-only body. Twelve new bodies (eight connected, two actor counters, two editor counters/custody) compiled, none ran. Four-team source review found no remaining correction; a missing fixture import was corrected before compile. No behavioral production correction was required.

Source assertions cover changed joint success/both stale checkpoints, last-item removal, invalid policy/item/count/slot, live revocation/revision, changed geometry versus preaccepted target conflict, growth-cap failure discarding actor staging, owner/action/copy-budget custody, notice-full retry and counter exhaustion/drop. BTree allocation can abort during private staging; no recoverable allocator guarantee or process-level/disk atomicity is proved. Existing ordered partial record receipts stay explicit, recovery staysUnsupported.

M23 source/existing324608-byte executable remain unchanged/unrun, SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0. No geometry/fixture/helper/provider/callback/FS scenario/runtime/auth/crypto/HTTP/server/client/oracle/gameplay executed. No installs/dependencies/credentials/Railway/main merges/agent PRs. Real auth, vanilla parity and runtime/durable behavior remain unverified.

## M32 compile-only evidence - 2026-10-11

Formatting/check, offline all-target checking, --no-run fixture linking and warnings-denied Clippy passed with installed Windows Rust 1.97.1, two jobs and CARGO_INCREMENTAL=0. Eight new bodies compile only, none ran; 376 authored bodies,375 Windows-enabled plus one existing Unix-only body. Four-team final source review found no required behavioral correction. A scoped large-enum allowance preserves failure proposals inline without allocation after earlier requests commit.

M23 source/existing324608-byte executable remain unchanged and unrun, SHA2565A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0. No geometry/fixture/helper/provider/callback/FS scenario/runtime/auth/crypto/HTTP/server/client/oracle/gameplay executed. No installs/dependencies/credentials/Railway/main merges/agent PRs. Ordered partial record receipts remain explicit; recovery capability Unsupported and loading blocked. Real auth, vanilla parity and runtime/durable behavior remain unverified.

## M33 compile-only evidence - 2026-10-11

Formatting/check, offline all-target checking, --no-run fixture linking and warnings-denied Clippy passed with installed Windows Rust 1.97.1, two jobs and CARGO_INCREMENTAL=0. Nine new bodies compile only;385 total,384 Windows-enabled plus one Unix-only. Four-team source review found no production correction; borrowed matching fixed one fixture ownership error. Compiler-emitted LLVM text supplies exact retained sizes and fixed-allocation inspection in M33_COMPILER_SIZE_REPORT.md; no binary/probe executed. Compile-time budgets enforce individual1024bytes, fixed-object sum16KiB, M32result256KiB and pendingintent32KiB. These exclude allocator/backend/runtime stack headroom.

M23 source is unchanged and no executable launched. All-target fixture linking rebuilt the324608-byte status executable; final SHA256D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586. See M34_ARTIFACT_RECONCILIATION.md; original executable bytes were not preserved. No tests/geometry/helpers/providers/callbacks/FS scenarios/runtime/network/auth/game/oracle/install/credentials/Railway/main merges/agent PRs. Recovery Unsupported; loading blocked; ordered partial persistent receipts explicit; vanilla parity unverified.

## M34 compile-only evidence - 2026-10-11

Formatting/check, offline all-target checking, --no-run linking and warnings-denied Clippy passed with Windows Rust1.97.1, two jobs and incremental disabled. Six new bodies compile only;391 total,390 Windows-enabled plus one Unix-only. Four-team source review found no production correction; fixture import/unused-constant warnings corrected before final pass. Compiler text records480-byte occupied errors,592-byte rows,56-byte intents,151552-byte maximal initialized row payload and14336-byte pending payload. Enforced individual1024-byte/row256KiB/pending32KiB/expandedfixed16KiB ceilings are logical budgets, not total heap or runtime stack guarantees.

M23 source is unchanged and no executable launched. All-target fixture linking rebuilt the324608-byte status executable; final SHA256D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586. See M34_ARTIFACT_RECONCILIATION.md; original executable bytes were not preserved. No tests/geometry/helpers/providers/callbacks/FS scenarios/runtime/network/auth/game/oracle/install/credentials/Railway/main merges/agent PRs. Recovery Unsupported/loading blocked, persistent partial receipts explicit, vanilla parity unverified.

## M35 compile-only evidence - 2026-10-11

Formatting/check, offline all-target check, --no-run linking and warnings-denied
Clippy passed with installed Windows Rust1.97.1, two jobs, incremental disabled.
Eleven new bodies compiled and never ran;402 authored/401 Windows-enabled plus
one Unix-only. Four-team independent source review found no remaining correction.
Compiler LLVM text gives retained proposal/failure/report sizes200/256/64 bytes.
See M35_INTEGRATION.md and M35_BODY_SWEEP.md for limits, charge/contact/tie policy
and exact commit boundary. This is original host behavior, not verified vanilla
physics. No runtime, geometry, helper, fixture, callback, FS scenario or network
executed. M23 source preserved; ordinary unrun build/link permitted, current
324608-byte status executable SHA256D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586.
Build inputs are reviewed workspace source, unchanged Cargo manifests/lock,
installed Rust1.97.1/MSVC, offline dev/test, two jobs, incremental disabled.
Auth failclosed/recovery Unsupported/loading blocked; no installs/dependencies,
credentials, Railway/main/PR actions. Runtime behavior and parity remain unverified.

## M36 compile-only evidence - 2026-10-11

Formatting/check, offline all-target checking, --no-run linking and Clippy with
warnings denied passed on Windows Rust1.97.1/MSVC, incremental disabled, two jobs.
Eight new fixture bodies compile only;410 authored,409 Windows-enabled plus one
retained Unix-only. Four-team source review found no required behavioral fix;
unused production import removed before final checks. Compiler LLVM text records
connected proposal384/failure448 bytes, each enforced1024-byte value ceiling.
M36_INTEGRATION.md records source/build hashes, preserved baselines, finite swept
movement bounds, original contact/tie/charge/stage policies and next milestone.
No execution of any fixture/helper/geometry/FS scenario/callback/runtime/network.
Current unrun324608-byte status exe SHA256D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586;
ordinary rebuild/link permitted and source preserved. Build reviewed workspace,
unchanged Cargo manifests/lock, installed Rust1.97.1/MSVC offline dev/test, twojobs,
incrementaldisabled. Auth failclosed, recoveryUnsupported/loadingblocked. No
installs/dependencies/credentials/Railway/main/PR actions. Runtime behavior,
physical memory/timing, real auth, durability and vanilla parity remain unverified.

## M37 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, --no-run linking, warnings-
denied Clippy and compiler LLVM emission passed on installed WindowsRust1.97.1/
MSVC, twojobs, incrementaldisabled. Ten new source bodies compile only;420total,
419Windows+1Unix. Four-team source review found no required correction. Compiler
text:attempt448/row528/intent48 bytes;256rowpayload135168/pending12288 bytes.
See M37_INTEGRATION.md for batch caps, custody/fresh-state and buildinputs.
Current unrun324608-byte statusexeSHA256D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586.
No fixture/helper/geometry/callback/FS scenario/binary/network/auth/runtime
execution. Protected source/baselines preserved; no installs/dependencies,
credentials/Railway/main/PR actions. Runtime/parity/durability unverified.

## M38 compile-only evidence - 2026-10-11

Formatting/check, offline all-target compilation, --no-run linking and warnings-
deniedClippy passed with installed WindowsRust1.97.1/MSVC,twojobs,incrementaldisabled.
Eightnew bodies compile only;428authored/427Windows+1retainedUnix-only. Four-team
source/fixture review found no required correction. CompilerLLVMtext gives
error448/row528/intent48bytes; maximum256rowpayload135168/pending12288bytes;
logical ceilings exclude allocator/references/stackheadroom. M38_INTEGRATION.md
records exact sourcecandidate, acceptancecriteria, buildinputs/binaryhash andlimits.
Current unrun324608-byte statusexeSHA256D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586.
No fixture/helper/geometry/FS scenario/callback/binary/network/localhost/auth/
recovery/runtime executed. Baseline preserved; no installs/dependencies/credentials,
Railway/main/PR actions. Runtime/parity/durability/real auth remain unverified.
