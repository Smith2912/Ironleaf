# Ironleaf original implementation

This branch begins a separately authored Rust server implementation. Java 26.3
behavior is the first target, then Bedrock through a shared simulation, then an
original mod API. This is a library foundation with an opt-in status-only experiment, not a playable server.
The experimental Java session slice now parses caller-profiled handshake/status
frames and constructs bounded responses without network I/O. Release-target
selection still rejects unsupported profiles.

No release is supported yet. Official version metadata establishes protocol 777
and world data version 5023 for 26.3; this establishes no packet schemas. M2 adds
bounded internal snapshot serialization and atomic decode/restore, with no
Minecraft storage-format claim.
M3 adds a borrowed structural NBT parser with explicit named file and unnamed
network root modes, and an internal framed parsing slice. Strings remain raw
bytes; this is not verified release NBT or packet-schema compatibility. M4 adds
typed borrowed views and optional bounded modified UTF-8 validation, preserving
UTF-16 units separately from scalar character iteration. Compilation
does not establish compatibility, performance, or correctness at runtime.

M5 adds paired original NBT records and canonical text output. M6 adds bounded
trusted-root host persistence and one-chunk edits/checkpoints; M7 adds explicit
lifecycle/dirty-discard rules. M8 connects these through bounded original operator
commands in ironleaf-host. Nine library crates now provide an edit/save/reload
application boundary. No CLI, game server, vanilla storage or packet mapping exists.
Windows directory-sync acknowledgement and crash recovery remain unproved.

Read [the current developer status](docs/DEVELOPER_STATUS.md), [the architecture and milestone plan](docs/ARCHITECTURE.md),
[provenance](docs/PROVENANCE.md), and [validation](docs/VALIDATION.md).

Compile only with `cargo check --workspace --all-targets --offline -j 2` and
`cargo test --workspace --no-run --offline -j 2`. Never omit `--no-run` under the
current user restriction. No dependencies need downloading.

M9 adds [bounded two-chunk sessions](docs/WORLD_SESSION.md) and original frame-to-session routing. [Packet evidence](docs/PACKET_EVIDENCE_LEDGER.md) and [world-generation requirements](docs/WORLDGEN_REQUIREMENTS.md) record concrete target gaps. Java 26.3 support remains unimplemented.

M10 connects [bounded original point movement](docs/MOVEMENT_CONTRACT.md) to resident chunk queries. This is integer-cell motion with caller-defined collision meaning, not Minecraft player physics. The pinned generated schema candidate in PACKET_EVIDENCE_LEDGER.md remains unverified and no release profile is enabled.

M11 adds an explicitly opt-in [Java26.3 handshake/status candidate](docs/M11_HANDSHAKE_STATUS.md) using bounded parent-supplied pinned schema facts. It recognizes login/transfer but rejects both. Strict matching, sequencing and pong echo remain documented original policies. General release/gameplay profile selection stays disabled; no sockets or user acceptance evidence exists.

M12 adds a bounded [candidate stream owner](docs/M12_STREAM.md) for fragmented/coalesced input and acknowledged queued output, without I/O. [Java connection requirements](docs/JAVA_CONNECTION_ROADMAP.md) map the remaining login/configuration/play schema, security and lawful registry dependencies.

M13 adds a [bounded socket-free callback driver](docs/M13_DRIVER.md), connecting caller read/write results to candidate stream ownership. Shared budgets, directional Pending, EOF and partial-write acknowledgement are explicit. No callback, socket or network scenario has executed.

M14 adds [bounded connection ownership](docs/M14_CONNECTIONS.md): fixed admission slots, generation handles, aggregate buffer/work credits and round-robin sweeps. Closing, cancellation and explicit retirement keep transport custody visible. Fairness and liveness remain design claims pending user runtime checks.

M15 adds pure bounded [login field codecs](docs/M15_LOGIN_CODECS.md) for eleven parent-supplied pinned layouts and a separate [fail-closed login gate](docs/M15_LOGIN_GATE.md). A decoded hello is an untrusted identity claim and stops at AuthenticationBlocked. No authentication, security negotiation, configuration transition or login transport support is enabled.

M16 adds [public-spec numeric primitives and original bounded terrain](docs/M16_GENERATION.md), connected to [dirty resident editing and movement](docs/M16_GENERATION_INTEGRATION.md). The generator uses original opaque states and caller bounds; it is internal test terrain, not vanilla world generation. [Development gates](docs/DEVELOPMENT_BLOCKERS.md) distinguish user-owned acceptance/data permission from safe work still available.

M17 connects [bounded generation to resident sessions](docs/M17_SESSION_GENERATION.md), including conflict rejection and aggregate entry accounting. A separate [pure authentication provider contract](docs/M17_AUTH_CONTRACT.md) validates bounded claims and response correlation; evidence flags remain caller assertions and login stays blocked. Ten new fixture bodies compile only.

M18 adds [bounded generation jobs](docs/M18_GENERATION_JOBS.md) and [resident command queues](docs/M18_SESSION_QUEUE.md). Private stages become dirty residents only through explicit commit; cancellation cannot undo a committed resident. Stale/foreign tokens, duplicates and backpressure are explicit. Conservative caller credits bound generation attempts, without runtime or vanilla parity claims.

M19 adds [bounded actor custody](docs/M19_ACTORS.md) with private owner/slot/generation handles, revision checks and recoverable inventory admission. Actor movement reads resident terrain and shares a revision with atomic inventory transfers. Handles select trusted host custody; they establish no login identity or permissions. Actor state is not persisted by world checkpoints.

M20 adds [bounded requested actor intent](docs/M20_ACTOR_INTENTS.md) and [original frame admission](docs/M20_ACTOR_FRAMES.md). Parsing carries no actor identity, permission or revision. A trusted host binds handles separately; conservative work credits gate ordered dispatch. Rejected batches retain intent, while accepted individual failures consume it with explicit outcomes and preserve affected actor state.

M21 adds [coordinated original actor/world persistence](docs/M21_COORDINATED_CHECKPOINT.md), [bounded actor records](docs/M21_ACTOR_RECORDS.md) and [fresh-owner restore/checkpoint custody](docs/M21_ACTOR_CHECKPOINT.md). Ordered per-record receipts expose partial commits; no cross-record atomicity or crash recovery is claimed. Host write failures retain temporary record data for inspection.

M22 adds [host-issued bindings and revocation](docs/M22_BINDINGS.md), [dispatch-time authority resolution](docs/M22_BOUND_INTENTS.md) and [original bound-frame admission](docs/M22_BOUND_FRAME.md). Disconnect/revoke/reconnect invalidates old tokens and queued intent. These pure host policies do not authenticate network identity; LoginGate stays blocked.

M23 provides an [opt-in executable status-only path](docs/M23_STATUS_HOST.md) through existing bounded Java candidate owners and standard-library nonblocking TCP. It defaults disabled, accepts only literal loopback binds, identifies Experimental Ironleaf and rejects login/transfer. Source and binary compiled only; no sockets or runtime were exercised. Exact future user-run command and timed cleanup limits are documented.

M24 records a separately reviewed [proposed bounded journal/manifest recovery contract](docs/M24_RECOVERY_CONTRACT.md). It is design only: exact raw BEFORE/AFTER identity, retained partial evidence and bounded inspection are specified, while raw storage comparison, durable issuance and platform sync capabilities remain unimplemented.

M25 implements [bounded journal codecs](docs/M25_JOURNAL.md), a [pure recovery-decision planner](docs/M25_RECOVERY_PLANNER.md) and [M21 receipt integration](docs/M25_RECEIPT_INTEGRATION.md). Exact validated raw identity and bounded observations produce explicit inspection/retention/blocking decisions. All decisions flag the absent filesystem adapter; caller sync labels never authorize loading or recovery. Thirteen new fixture bodies compile only. Filesystem publication, durable issuance and recovery execution remain absent.

M26 adds [bounded raw observation and exact recheck](docs/M26_OBSERVATION.md) while borrowing the existing locked HostStore. It retains raw plan/mark and target evidence, including failure prefixes, with finite operation/byte/read-call credits. It supplies no mutation or recovery authority and reports durability capability Unsupported. The next parallel gameplay slice is [bounded block interactions and neighbor work](docs/M26_NEXT_GAMEPLAY.md), proposed only.

M27 implements [resident interactions and neighbor work](docs/M27_INTERACTIONS.md). Actual changed edits emit bounded ordered notices; read-only support evaluation returns CAS proposals for later explicit application. Whole admission/work failures preserve queue/world custody, and finishing returns pending notices or the complete dirty session. Eight connected fixture bodies compile only. [M28 host-bound block requirements](docs/M28_BOUND_BLOCK_REQUIREMENTS.md) remain design-only in this milestone.

M28 connects [host-bound block requests](docs/M28_BOUND_BLOCKS.md) to M27. Pending binding tokens resolve against current actors/grants during dispatch; original actor-revision, resident-cell and host-selected reach checks filter one ordered CAS batch. Revoked requests consume accepted intent without edits/notices. Actor state is unchanged while real block changes preserve world dirty ownership. Eight new fixture bodies compile only; real authentication remains blocked.

M29 implements [bounded exact block selection](docs/M29_SELECTION.md) against a private admitted host shape catalog. Integer-tick segments, exact fractions, closed endpoints and deterministic ties require all conservative candidate cells to be resident and mapped. Eight original in-memory fixture bodies compile only. [M30 placement requirements](docs/M30_PLACEMENT_REQUIREMENTS.md) describe the next live-authority/reselection/CAS seam; production drafts remain outside Cargo/Git at this milestone.

M30 connects [readonly host-bound placement proposals](docs/M30_PLACEMENT.md) to current bindings, actor revision/residency/reach, the same immutable shape catalog and existing world ownership. Explicit action reselects the entire hit before captured-target CAS; revoked grants and changed geometry reject with proposal custody retained. Eight connected bodies compile only. The [next obstacle](docs/M30_INTEGRATION_REVIEW.md) is atomic inventory/world effects, not enabled by this world-only action.

M31 implements [joint item/world placement](docs/M31_ITEM_PLACEMENT.md). Trusted item cost and exact stack evidence join current authority/reselection to two private staged guards. Both candidates are ready before an infallible live commit; conflict/no-change refuses before any debit, world metadata or notices. Twelve new source bodies compile only. In-memory returned-error atomicity does not add cross-record disk durability or recovery authority.

M32 adds [bounded serial item placement](docs/M32_ITEM_QUEUE.md). Requests see earlier joint commits; original intents, per-request metadata and failed action proposals survive queue consumption. Eight new bodies compile only. The [next obstacle](docs/M32_INTEGRATION_REVIEW.md) is bounded actor-body occupancy before placement.

M33 adds [trusted actor-body occupancy](docs/M33_OCCUPANCY.md) before [joint item placement](docs/M33_OCCUPIED_PLACEMENT.md), with exact contact policy and aggregate actor/world revision revalidation. Nine new bodies compile only. [Compiler size evidence](docs/M33_COMPILER_SIZE_REPORT.md) and enforced retained-value budgets constrain inline custody growth without runtime probes.

M34 connects [bounded occupied placement dispatch](docs/M34_OCCUPIED_QUEUE.md) to fresh per-request actor/world observations and retained original intent/proposal custody. Six new bodies compile only. [Static occupied-row evidence](docs/M34_COMPILER_SIZE_REPORT.md) records592-byte rows and enforced per-batch payload limits.

M37 adds [serial collision-motion intents](docs/M37_COLLISION_QUEUE.md) with finite shared batch geometry/work pools and explicit pending/failure custody. M38 connects [body-aware motion and inventory intents](docs/M38_BODY_ACTOR_INTENTS.md) through original bounded frame admission. Fresh authority/revisions are checked per request after prior accepted effects. See [developer status](docs/DEVELOPER_STATUS.md) for actual compiler coverage, unexecuted acceptance candidate and playable/login limitations; milestone numbers do not measure percent complete.

M39 adds [pure bounded configuration payload codecs](docs/M39_REQUIREMENTS.md)
from a finite pinned fact relay; negotiation and login stay blocked. M40 adds
[guarded resident actor admission](docs/M40_RESIDENT_ACTOR_ADMISSION.md), coupling
host actor/inventory custody to resident world and body geometry. These are steps
toward a playable path, without authenticated joins or compatible play output.
M41 adds [bounded nested configuration payloads](docs/M41_REQUIREMENTS.md) and a
[pure first-frame helper](docs/M41_FRAME_CONTRACT.md). Registry/tag/pack/report
fields share aggregate bounds; borrowed structural NBT proves no component or
registry semantics. Authentication, bootstrap and finish remain blocked.
M42 adds [bounded resident state projection](docs/M42_WORLD_CONNECTION_DESIGN.md) using explicit caller mappings and immutable owner custody. Six more fixtures compile only; [integration evidence](docs/M42_INTEGRATION.md) records the current gates. No registry dataset, palette or chunk packet is supplied.

M43 adds an [original bounded palette container](docs/M43_PALETTE_CONTRACT.md) over resident projections. Seven more fixtures compile only. [Compiler evidence](docs/M43_INTEGRATION.md) distinguishes original packing from unverified Minecraft section encoding.

M44 adds [bounded candidate play payloads](docs/M44_PLAY_CONTRACT.md) and [pure outbound framing](docs/M44_FRAME_CONTRACT.md) for keepalive, position and opaque chunk/light outer data. [Compiler evidence](docs/M44_INTEGRATION.md) records thirteen new unrun bodies and the typed-builder/section/bootstrap gaps.

M45 adds [typed bounded chunk outer construction](docs/M45_CHUNK_BUILDER_CONTRACT.md) connected to candidate framing. Ten new bodies compile only. The [capability map](docs/REMAINING_CAPABILITIES.md) names concrete remaining server features and evidence gates; M46 proceeds with original world light computation.

M46 adds [original bounded resident block light](docs/M46_LIGHT_CONTRACT.md), computing a finite local fixed point from explicit host properties and historical faces. Seven new bodies compile only. [Evidence](docs/M46_INTEGRATION.md) preserves the wire/skylight/registry/activation gates and identifies bounded output delivery as the next source gap.

M47 adds [bounded owned frame delivery custody](docs/M47_DELIVERY_CONTRACT.md). Retained Vec capacity survives partial offsets and releases only at whole-front completion; private tokens and terminal cleanup report local bookkeeping, not peer delivery. [Integration evidence](docs/M47_INTEGRATION.md) records ten prospective unexecuted bodies and compiler evidence separately. Transport scheduling, correlation, authenticated joins and compatible gameplay remain gated.

M48 adds [bounded output-only scheduling](docs/M48_DELIVERY_SCHEDULER.md) over borrowed delivery owners/transports, with shared write budgets and rotating fair visits. Eight new bodies compile/link only; [compiler evidence](docs/M48_INTEGRATION.md) records passed gates and the current unrun artifact. Completion correlation, authenticated joins and valid configuration/chunk data remain gated; the status executable is not connected to this scheduler.

M49 adds [local generation/progress and completion handoff](docs/M49_CONTRACT.md) to delivery scheduling. Eight new bodies compile/link only; [integration evidence](docs/M49_INTEGRATION.md) records 533 authored bodies and the unrun artifact. Whole-write receipts remain caller reports; stateful reply correlation and authenticated playable sessions remain gated.

M50 adds [exact bounded keepalive/teleport correlation](docs/M50_CONTRACT.md), with two fixed records and a permanent delivery-generation claim. Twelve new bodies compile/link only; [evidence](docs/M50_INTEGRATION.md) records 545 authored fixtures. Cancellation and closure cannot imply delivery or revive eligibility. The [conditional native authentication assessment](docs/AUTH_ADAPTER_FEASIBILITY.md) and [smallest playable critical path](docs/PLAYABLE_SLICE_CRITICAL_PATH.md) identify the next concrete gates; no playable join is enabled.
