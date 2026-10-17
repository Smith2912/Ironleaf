# Team assignments and first integration

All teams actually ran as local collaboration workers. They shared the separate
rewrite workspace with strictly disjoint writes, not the inherited checkout.
No source-copy permission or runtime authority was added by delegation.

| Team | Local worker | Exclusive source ownership | First delivered milestone |
| --- | --- | --- | --- |
| Protocol/network | protocol_team | ironleaf-wire source/tests, team-wire.md | Bounded transactional UTF-8/UTF-16-policy reader, signed i32, wire review |
| World/chunk/storage | world_team | ironleaf-world source/tests, team-world.md | Sparse bounded loaded chunks, negative coordinates, snapshots, capacity atomicity |
| Gameplay/entities/inventory simulation | simulation_team | ironleaf-sim source/tests, team-sim.md | Ordered logical steps, compare-and-set outcomes, bounded atomic inventory transfers |
| Integration/provenance/review | Lead | Cargo/lockfile, ironleaf-model, ironleaf-integration, shared docs | Frozen v0.1 contracts, connected internal slice, completeness/dossier, final compile checks/publication |

Cross-team reviews were read-only. Wire reviewed integration; world reviewed
simulation/inventory/integration; simulation reviewed world. Lead reviewed and
integrated all source and preserved shared Cargo ownership. Teams completed the
bounded first milestones, not Minecraft behavior or their entire named domains.

Successor ownership is the same: protocol obtains a release-specific status/
handshake dossier before mapping IDs; world can design bounded original snapshot
restore/recovery contracts without claiming region-format parity; simulation can
extend explicit internal command validation/lifecycle without inventing gameplay.
Lead changes shared contracts only after consumer review and keeps the
completeness matrix current. Prefer a new connected slice per milestone.

## M1 delivered ownership

The same three workers were resumed for M1. Protocol owns the Java session crate
except lead-owned profile.rs; world owns atomic snapshot restore; simulation owns
the bounded FIFO. Lead owns profile validation, the queued restore integration,
metadata research, shared Cargo changes and publication. Snapshot/queue/status
source reviews remain read-only across team boundaries. No network endpoint or
server was created, and no test source executed.

## M2 delivered ownership

The same workers resumed: world authored the internal ILCS codec and seven test
bodies; simulation reviewed its bounds, ordering and restore/queue interaction;
protocol researched release schemas and reviewed codec/identity separation.
Lead independently verified metadata only, added the factual identity API and
decode/restore slice, reviewed every changed source, compiled and published.
No server, client, test execution or deployment occurred. Numeric identity is
established; release packet schemas remain unresolved.

## M3 ownership

World authors the borrowed structural NBT parser and contract document;
simulation independently authors parser edge-case test source and reviews
traversal bounds. Protocol researches public NBT/root/text and release packet
evidence, then reviews parser policies against evidence. Lead owns Cargo,
internal framed integration and its test source, source review, compile checks,
shared records and publication. All workers use disjoint paths; no runtime
execution, imported implementations or game data is authorized.

## M4 ownership

World authors typed views and independent view fixtures; simulation authors
modified UTF-8 validation, prefixed Reader handling and text fixtures. Protocol
reviews public encoding evidence and targeted release requirements. Lead adds
the text module and typed internal frame integration, reviews changed contracts,
and owns final compile-only validation/publication. Workers cross-review text,
views and integration read-only. Zero heap use and unit/scalar distinctions are
explicit policies; no release profile becomes supported through generic parsing.

## M5 ownership

World authors strict paired chunk records and fixtures; simulation authors
canonical raw UTF-16 encoding and fixtures. Protocol researches public writeUTF
and targeted release sources and reviews both writers. Lead owns storage Cargo,
module/integration restore and frame-to-queue fixtures, final source review,
compile-only checks and branch publication. World/simulation cross-review;
all agents preserve disjoint ownership and freeze before final compilation.

## M6 ownership

World owns host persistence, envelope/read/commit policy and filesystem fixture
source. Simulation owns the one-chunk edit owner, captured checkpoint tokens and
pure fixture source. Protocol independently verifies primary filesystem API
contracts and reviews source/error paths. Lead owns module wiring, synchronous
checkpoint coordination, connected filesystem fixture source, shared records,
final compilation and branch publication. Workers cross-review host/editor and
integration read-only, and freeze before final compile-only checks.

## M7 ownership

World owns one-resident host lifecycle and policy documentation; simulation owns
independent lifecycle fixture source and reviews production. Protocol reviews
state/error custody and parity blockers. Lead wires modules, reviews all changed
source, updates shared evidence, compiles only and publishes M7 before starting
M8. No mutable lifecycle escape or implicit destructive cleanup is introduced.

## M8 ownership

World owns operator grammar and its document; simulation owns ordered runner,
independent runner fixture source and its document. Protocol reviews all shared
contracts, production and source fixtures. Lead owns new crate Cargo/lib types,
independent parser vectors and connected raw-input fixture, final source review,
compile-only checks and publication. M7 is separately published before M8 work.

## M9 ownership

World authored session and worldgen requirements; simulation authored seven independent session fixtures and reviewed production; protocol researched packet evidence and independently reviewed contracts and fixtures. Lead owns module/default-state wiring, frame-to-session integration/eighth fixture, shared docs, compile-only verification and publication. All authored source independently reviewed, then frozen.

## M10 ownership

Simulation owns pure movement/contracts/eight vectors; world owns four resident-session connected fixture bodies. They independently cross-review each other's source. Protocol reviews all movement/wrapper/fixture contracts and records narrowly authorized generated-schema reference provenance/access gaps. Lead owns module/wrapper wiring, shared evidence, final source review, offline compile-only checks and isolated publication after M9.

## M11 ownership

Lead authored opt-in Java candidate/transfer recognition and module wiring; simulation authored eight independent candidate fixture bodies and reviewed production. World independently reviewed source, JSON/allocations/dependency boundary and fixtures; protocol reviewed evidence/candidate/fixtures and owns milestone/source ledger documentation. All source freezes before lead offline compile-only checks and isolated publication.

## M12 ownership

World authored stream and contract; simulation authored independent stream vectors and reviewed production; protocol reviewed stream/fixtures and authored Java connection requirements. Lead adds trivial state Clone/module export, reviews final source/contracts, maintains shared evidence, compiles only and publishes before M13 begins. No overlapping production/fixture writers.

## M13 ownership

World authored callback driver/contracts; simulation authored independent scripted callback source fixtures and reviewed production; protocol independently reviewed driver/fixtures and next connection/security/data gates. Lead owns module wiring, cross-package review/shared evidence, offline compile-only validation and isolated publication. M12 is separately published before M13.

## M14 ownership

World authors connections.rs and contract; simulation authors independent manager fixture source; protocol reviews production/contracts/fixtures and records the review. Lead owns cancellation seam and module wiring, cross-package review, shared evidence, compile-only validation and publication. Four teams retain disjoint writes. M14 publishes before the parent-supplied bounded login codec milestone; no socket/runtime/security shortcut is authorized.

## M15 ownership

World authors login payload codecs and contract; simulation authors independent
literal codec fixture source; protocol records bounded parent evidence and reviews
all source/contracts/fixtures. Lead owns fail-closed gate and its three source
fixtures, module wiring, shared docs, final compilation and isolated publication.
M14 published first. No authentication, crypto, secrets, services or runtime checks.

## M16 ownership

World owns Java numeric/generation source and primary-spec research/contracts;
simulation independently authors five numeric and five terrain source fixtures.
Lead owns module exports, generated editor adapter and two edit/movement fixtures,
shared documentation, compile-only verification and isolated publication. Protocol
reviews connected editor integration while independently developing the separate
M17 pure provider contract. World/simulation independently cross-review all M16
source; auth source is not exported or included in the M16 publication.

## M17 ownership

World owns session admission/generation integration and its contract; simulation owns six independent connected fixture bodies. Protocol owns pure auth source/contract/evidence ledger. Lead owns auth export and four fixture bodies, shared documentation, compile-only checks and isolated publication. Independent production and fixture reviews found no required correction. No runtime or provider invocation.

## M18 ownership

World owns generation scheduler production/contracts. Simulation owns independent connected job fixtures and simulation integration evidence. Lead owns resident command queue, five fixture bodies, module exports, shared docs and final compile/publication. Protocol reviews production/fixtures/custody and records bounds/gates. Existing agents/models reused under the explicit four-team authorization. No execution by any team.

## M19 ownership

World owns actors production and custody contract; lead owns six independent actor fixture bodies, export, shared evidence and compilation/publication. Protocol independently reviews production/contracts/fixtures and freezes M19-only evidence. Simulation authors the separate M20 intent boundary in staging until M19 publishes. Existing four agents/models reused; no test/runtime/callback execution.

## M20 ownership

Simulation owns fixed-field intent parser/queue/dispatch and nine connected fixture bodies. Lead owns original internal frame adapter, two separate fixture bodies, export/shared evidence/compilation/publication. World and protocol independently review all production/eleven source fixtures/contracts, record findings and freeze evidence. M19 published and verified first; M20 test source staged outside Cargo discovery until then. All four existing teams/models retained, no execution by any team.

## M26 ownership

World owns host/observation.rs and its bounded observation contract. Protocol owns five independent prospective fixture bodies and review evidence. Simulation reviews production/fixtures and proposes the next original gameplay slice from existing source. Lead owns module export, independent source review, shared documentation, compile-only checks and publication. Existing four-team agents were reused under explicit parent authorization; no worker or lead runs filesystem scenarios, tests or runtime.

## M27 and M28 ownership

World owns resident_interactions.rs and its contract. Simulation owns eight independent connected fixture bodies and simulation review. Protocol reviews all production/fixtures/contracts and drafts separate M28 bound-block requirements. Lead owns module export, full independent source review, shared evidence, compile-only validation and publication. M28 prototype is authored outside Git/Cargo by lead; protocol owns its independent prospective fixtures, with world/simulation read-only review. Existing authorized four-team agents reused, no runtime execution.

## M31/M32 ownership

Simulation owns M31 actor staging/counter source and its review; world owns snapshot/editor/session/notice guards and counter source; protocol owns connected requirements/fixtures/review. Lead owns joint wrapper/queue/export, full independent review, shared evidence, compile-only checks and publication. All four reused authorized teams reviewed M32 queue/eight fixtures. Worker files frozen before lead staging. No team executes tests/runtime/helpers/scenarios.

## M33 ownership

World owns occupancy source/contract; simulation owns additive actor scan getters, integration/Java retained-size assertions and audit; protocol owns nine connected fixtures/requirements/review. Lead owns occupied wrapper/exports, independent review, static compiler evidence, compile-only validation and publication. Existing four authorized teams retained. M34 production/fixture drafts stay outside Cargo/Git until exact M33 publication; workers execute no compiler/runtime.

## M34 ownership

Lead owns occupied queue/export/dedicated static budgets/compiler evidence; protocol owns six connected fixtures/requirements/review; world and simulation independently review all source/fixtures/new budgets. Existing four authorized teams reused and files frozen before final compile/publication. Supplemental protocol size-review evidence recorded under M34; exact published M33 files preserved. No worker executes compilers/helpers/runtime; lead compile-only.
