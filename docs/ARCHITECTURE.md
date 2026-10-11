# Architecture and milestone plan

The 2026-10-11 cloud continuation approval supersedes historical compile-only
validation restrictions for bounded isolated original tests. Those observations
are recorded separately in M51_CLOUD_VALIDATION.md; they establish no reference
comparison, authenticated connection or playable-server acceptance.

## Objective and definition of 1:1

The first compatibility comparator is the owner's requested Java Edition 26.3.
The official release announcement confirms that release label; exact build
identity is anchored to verified official metadata: protocol 777 and world data
version 5023. Full packet/profile and registry schemas remain unverified; bounded
derived handshake/status/login layouts are recorded separately with their limits.
Human-written code is not presumed inferior;
existing implementation incompatibility has not been measured by this work.
The rewrite is an ownership and design decision, not a proven speed improvement.

For each supported scenario, 1:1 means the same observable accepted inputs,
packet semantics, state transitions, tick ordering, numerical rounding, random
stream effects, side effects, inventory/identity results, disconnect behavior,
and persisted state/reload results as the exact comparator under matched initial
state, seed, configuration and input sequence. Timing means logical tick timing
unless a scenario explicitly includes wall-clock behavior. Equivalent bytes must
be required where clients/formats depend on them; unstable IDs and permissible
ordering need documented comparison rules. Every deviation is recorded rather
than silently called equivalent. Resource-hardening policies may deliberately
reject some input; those remain named differences until reviewed.

An implemented scenario remains unverified until evidence covers its full chain.
Bounded isolated original tests supply local observations under the cloud
continuation approval, but allow no runtime parity claim. User-run interactive
checks remain separate; no oracle is launched in this step. A finite
scenario set cannot establish universal parity. No supported gameplay coverage
exists at this milestone.

M16 supplies public-spec Java numeric primitives and an independently authored
random-column terrain policy. Its staged snapshots connect to dirty editing and
point movement; this internal terrain is separate from vanilla noise, biomes,
surfaces, structures and lighting. Java PRNG arithmetic does not establish game
PRNG selection, seed derivation or generation call order.

## Proposed ownership and data flow

```mermaid
flowchart LR
  J[Java adapter + version profile] --> Q[Bounded validated commands]
  B[Later Bedrock adapter] --> Q
  Q --> S[Simulation tick owner]
  S --> W[World state]
  W --> P[Storage snapshots + transactions]
  S --> E[Ordered domain events]
  E --> J
  E --> B
  M[Later mod capability host] --> Q
  E --> M
```

`crates/ironleaf-wire` owns borrowed byte parsing,
uncompressed frame encoding/decoding and the unresolved profile boundary.
It has no sockets, file I/O, async runtime, world state or gameplay dependencies.
The team expansion adds `ironleaf-model` shared contracts, `ironleaf-world`
resident sparse chunk storage, `ironleaf-sim` ordered mutation/inventory policy,
and `ironleaf-integration` an original internal envelope connecting them.
These are original infrastructure, not Minecraft behavior implementations.
M1 adds `ironleaf-java`, an experimental schema-driven handshake/status session
without sockets, plus snapshot restore and a bounded simulation FIFO. Lead-owned
profile validation has no built-in release mapping; target selection still
requires evidence. See M1_HANDSHAKE_STATUS.md for exact policy boundaries.
M2 adds bounded internal snapshot serialization in the world crate and an atomic
decode/restore integration boundary. No filesystem durability or Minecraft format
is implemented. Release identity is a separate factual metadata API; it does not
resolve a version profile. M3 adds ironleaf-nbt, a zero-heap borrowed structural
parser with explicit root modes, depth/work/length budgets and raw text bytes,
connected to an original internal frame. M4 adds typed borrowed access and explicit
modified UTF-8 validation, with separate unit/scalar semantics and raw-name lookup.
These supply no release schema, owned tree, encoding/decompression, region reader
or filesystem. Proposed further crates are
`ironleaf-storage` (format readers and transactional durability),
`ironleaf-server` (lifecycle and resource budgets), later `ironleaf-bedrock` and
`ironleaf-mod-host`. Add them when a cohesive vertical slice needs them, not as
empty scaffolding. Networking never directly mutates simulation or disk state.

The simulation owns ordered mutation. Network workers submit validated bounded
commands; snapshots and events carry tick/revision identities. CPU jobs operate
on snapshots and return proposed results checked for staleness at the owner.
Ordering-sensitive work stays serial until measured evidence permits parallelism.
Do not derive simulation identities from version-specific registry or packet IDs.

Storage owns bounded NBT/region parsing, migrations and atomic commit/recovery.
World owns in-memory state and explicit chunk lifetime; reads do not implicitly
perform disk I/O. Required loads are commands with defined ordering, avoiding
hidden side effects. Saves need snapshot consistency, identity persistence and
crash recovery before any old-world migration claim.

Each version profile will own protocol number evidence, state/direction packet
maps, field schemas, registry mapping and framing limits. Unknown profiles fail
closed. No implicit latest-version fallback. Bedrock translates its own identity,
transport and prediction semantics into shared commands; differences that cannot
be represented faithfully must be resolved before calling it equivalent.

Mod capabilities come after stable simulation contracts. Versioned commands and
ordered observation/cancellation points need explicit authority, quotas,
lifecycle and persistence. No Pumpkin/Bukkit/Fabric compatibility is promised.

## Contract-first milestones

| Stage | Deliverable | Acceptance and unresolved gate |
| --- | --- | --- |
| M0 delivered | Original bounded codecs, chunk/simulation/inventory foundation and connected internal slice; provenance and design | Compile only; runtime behavior unverified |
| M1 delivered | Experimental handshake/status, atomic resident restore and bounded FIFO | Compile only; no verified release schemas or sockets |
| M2 delivered | Internal snapshot codec and decode/restore; official protocol/world metadata identity | Compile only; no vanilla format, durability or release schema claim |
| M3 delivered | Bounded original structural NBT reader and internal framed parsing; continued Java status schema dossier | Explicit root modes, depth/tag/collection/string limits; compile only; no imported game data or vanilla schema claim |
| M4 delivered | Typed borrowed NBT views and bounded modified UTF-8 unit validation | Raw-name duplicate lookup, private validated views, unit/scalar distinction; compile only; no runtime parity claim |
| M5 delivered | Canonical modified UTF-8 output and original paired NBT chunk record | Compile only; exact fields/root modes/entry policy, no vanilla save or durable I/O claim |
| M6 delivered | Bounded trusted-root host persistence and original edit/checkpoint/reload slice | Windows compile only; visible commit and sync acknowledgement distinguished, crash recovery unproved |
| M7 delivered | One-resident lifecycle with explicit dirty discard and returned blocked finish ownership | Compile only; no default resident replacement/autosave; Rust drop still caller responsibility |
| M8 delivered | Bounded original operator application joining lifecycle/edit/checkpoint/reload | Compile only; parse preflight and ordered outcomes, no runtime/Java commands claim |
| Later transport/world slices | Release-supported status/login/configuration; canonical world and durable storage | Verified packet/format contracts first; authentication/encryption/compression/recovery budgets; human observations when runnable |
| Later Java gameplay | Small Java simulation slices: movement, inventory, block interaction, then entities/ticks | Each slice lists full ordering/side-effect chain and coverage; user supplies in-game evidence; no broad parity claim |
| Later Java breadth | Broader Java behavior and performance characterization | Expand documented scenario coverage; performance improvements require separately authorized measurement |
| Later Bedrock | Bedrock adapter to the same simulation | Transport/profile dossier and documented semantic differences; user verifies cross-edition scenarios |
| Later mod API | Original mod API | Stable command/event capabilities, versioning, cancellation and persistence contracts; user validates mod lifecycle |

The next bounded task is host application lifecycle after M6 persistence and
edit/checkpoint delivery. Release schemas need primary evidence; no implementation
imports or runtime test authority is implied.

## M0 public contracts and risks

VarInt decode examines at most five bytes. It accepts nonminimal encodings,
rejects overflow bits and never advances a reader on failure. Fixed-width reads
are big endian. Raw `take` requires both requested length and application bound.
Frame decode borrows a supplied slice, returns one frame and consumed length,
and distinguishes incomplete transport from malformed packet ID within a complete
frame. Encode checks sizes and uses fallible reservation before copying bytes.
Frame caps are supplied application policy, not release constants. A transport
must separately cap receive buffers, aggregate connections, work/time and output
queues; a borrowed parser does not impose those budgets for its caller.

Compression, encryption, release-specific packet schemas and transport are absent.
M3 provides structural uncompressed NBT only, not release/world semantics.
Strict VarInt overflow handling and caller-selected prefix/body limits are not
verified 26.3 acceptance behavior. Uncompressed decoding must never be applied
after compression negotiation. Version resolution always reports evidence
required, preventing an unresolved release from being advertised as supported.

## M5 record boundary and next deliverables

Eight library crates now include ironleaf-storage: a strict original chunk NBT
record paired with the resident snapshot. Fixed ASCII schema names use canonical
modified UTF-8 bytes; the generic text writer independently supports caller raw
UTF-16 units. Both writers validate size/policy/capacity before mutating output.
The integration layer decodes a record before atomic resident restoration and
provides compile-only frame/view/restore/queue composition source. No file I/O,
Anvil layout, registry meaning or durability has been implemented.

M6 should implement bounded native host persistence of this exact named record:
explicit trusted storage root and coordinate-derived names, bounded reads,
create-new temporary files, complete writes/flush/sync, same-directory replacement,
error cleanup and precise platform crash/atomicity limits. Preserve the previous
record on precommit failure; distinguish replacement from durable acknowledgement.
Compile failure-path fixtures only under current authority; human runtime checks
remain pending. Avoid pretending filesystem APIs prove power-loss recovery.

M7 should connect bounded resident edit commands, ordered events and checkpoints
into one small original world edit/save/reload application boundary with explicit
capacity and conflict policy. Implement a concrete interaction before expanding
codec abstractions. Vanilla blocks, packets and gameplay require independently
verified release contracts; continue targeted public schema research alongside
these milestones. Bedrock and a mod API follow supported Java behavior slices.

## M6 host persistence and connected original edit slice

M6 adds a synchronous trusted-root host store and a one-chunk edit owner, connected
by the integration checkpoint coordinator. The host stores original ILCF v1
(13-byte magic/version/generation envelope plus exact named IronleafChunk NBT).
Coordinate identity is checked after decoding. Missing is distinct from parse or
I/O failure; failed loads never synthesize a replacement. Generic limits bound
one record and operation, not total world disk usage or global storage quotas.

A create-new lock provides single cooperating writer ownership. Caller-provided
roots must already be trusted and protected from hostile changes. Generated
coordinate names avoid untrusted path components; symlink/nonregular checks are
fail-closed policy, not a defense against a privileged or racing root mutator.
Crash leftovers are preserved for manual recovery rather than automatically
removed. No recovery scan executes or claims power-loss recovery evidence.

Snapshot revisions and disk generations have separate purposes. Only actual
state-changing edits dirty the owner and advance its revision; tick events retain
ordered simulation semantics. A prepared checkpoint binds content, position,
revision and expected disk generation. Before I/O the exclusive owner verifies
that binding. After replacement, generation advances even if directory sync is
unconfirmed; dirty state clears only after file and directory sync API success.
Windows portable std cannot confirm directory sync here, so dirty remains true.
Loading an existing file starts clean relative to loaded bytes; it does not prove
the prior writer's durable acknowledgement or power-loss persistence.

No unit/filesystem test, executable, server or Minecraft oracle runs in this
milestone. Runtime and crash acceptance stay with the owner. Next is a bounded
host application command loop with explicit load/edit/checkpoint/unload policy
and operator-visible errors; only then add transport using verified profiles.
Keep release-specific Java schemas/registry mappings independent and disabled.

## M7 bounded lifecycle

HostLifecycle owns the host store and at most one private resident editor. Resident
inspection is read-only. load/create reject any resident before disk access, so
neither clean nor dirty contents can be silently replaced. load never creates;
create_empty requires a validated missing disk record. Errors retain ownership.

UnloadPolicy::RequireClean rejects dirty state without discarding it or issuing
I/O. DiscardDirty is an explicit original-memory discard and reports that fact;
it never deletes or rewrites persisted data. Windows DirectoryUnconfirmed after
checkpoint remains dirty, so normal unload still refuses it. A visible record can
be reloaded only after the caller explicitly handles that dirty discard choice.

finish consumes the lifecycle but returns the whole owner in FinishBlocked if
dirty. The caller must keep that returned owner alive and resolve its state;
Rust Drop, process termination and callers intentionally dropping a blocked owner
cannot be prevented by this library. No implicit save, force unload or recovery.
The host lock is transferred on successful finish; releasing it remains explicit
host ownership, with the existing best-effort lock Drop behavior.

M8 next connects this lifecycle to bounded original operator commands and ordered
outcomes in a native host application boundary. This is a coherent world edit/save/
reload path, not a Minecraft packet adapter or a Java login/play implementation.
No filesystem fixture or executable is launched during authoring.

## M8 connected original operator application

ironleaf-host is a ninth library crate exposing bounded raw ASCII operator batches
through the existing lifecycle, simulation and host persistence. It is a callable
native application boundary, not a CLI/stdin process, server, socket or Minecraft
command implementation. Input takes explicit total-byte, raw-line-byte and command
caps. Full grammar/range validation and actual-count reservation precede command
execution. The outcome vector is reserved before any lifecycle action.

Status/create/load/edit/checkpoint/unload clean|discard execute serially with one
indexed outcome per command. A lifecycle error does not halt later commands; the
accepted batch is not transactional and later explicit actions still run. Edit
conflicts/world failures remain ordered simulation events. Checkpoint captures a
fresh token and reports generation/durability; no implicit retries or overrides.
Parse/count/allocation rejection causes no host action. The caller owns lifecycle
through every borrowed call and invokes finish separately, handling blocked owner.
There is no finish command or end-of-input behavior that drops pending state.

Next precise authorized milestone M9 is a bounded two-chunk world session: stable
coordinate lookup and deterministic edit/event routing across x/z boundaries,
per-chunk revisions/generations/dirty flags, explicit bounded load/create/unload,
and separate checkpoint outcomes for each chunk. Preflight capacity before load
or edit; reject dirty eviction. Preserve independently committed records on later
failure and label multi-chunk save as independent commits, never all-world atomic.
Connect a cross-boundary edit/save/unload/reload source fixture. Do not add vanilla
world generation, Java packet IDs, imported registry data or a profile fallback.

## M9 connected world ownership

WorldSession privately owns a HostStore and at most two sorted ChunkEditors. Resident and aggregate entry caps precede assignment/editing; accepted steps route ordered commands and report independent errors. Checkpoint-all performs sorted independent commits without whole-world atomicity. Original internal frames route through the same session; incomplete/malformed decoding has no step or world effects. See WORLD_SESSION.md, PACKET_EVIDENCE_LEDGER.md and WORLDGEN_REQUIREMENTS.md. No release profile enabled.

## M10 connected movement

Simulation owns allocation-free bounded integer-cell point traversal. It preflights requested Manhattan distance and endpoint arithmetic, checks the initial cell, visits every unit cell in X/Y/Z order under a query budget, and stages actor position until success. Solid cells stop only their axis; unavailable chunks or any error preserve the caller actor. The integration wrapper queries WorldSession without I/O or world edits. Opaque IDs gain collision meaning only through a caller policy. This is original motion, not Java entity dimensions, floating-point AABB resolution, gravity, velocity, prediction or tick parity. Actors are caller-owned and unpersisted. Next Java slice needs field-level permitted handshake/status evidence pinned in PACKET_EVIDENCE_LEDGER.md before a narrowly scoped original adapter; unsupported release profiles remain disabled.

## M11 narrow Java candidate boundary

Java26_3StatusCandidate privately wraps the original Session with fixed reference-backed packet IDs/intentions and official metadata identity777. Independent caller caps reduce the reference body/JSONbyte maxima. String byte lengths and UTF16caps are separate; bodies are capped2097151 with three-byte prefixes. The generic experimental schema remains caller-defined and Target resolution remains EvidenceRequired. Candidate transfer3 is explicitly UnsupportedTransfer after exact decode; login is UnsupportedLogin, neither transitions to authentication. Response rendering, byte/framing preflight and fallible allocations precede phase commit. Incomplete/errors preserve phase. No transport/world/storage dependency is introduced; actor/session simulation stays separate. Pinned generated-reference provenance is not clean-room or runtime acceptance. Parent schema facts prove layouts only; strict matching/UTF8/overflow policy, request-before-ping, structured JSON subset, echo and logical closure are original policies with unverified release equivalence.

## M12 stream ownership

CandidateStream owns reserved bounded input and at most two queued output frames. Parsing stages a clone of the allocation-free candidate state; output credit and exact payload success precede phase/input commit. Whole-frame byte/count budgets bound each processing call. Partial output acknowledgement retains the full frame's credit until completion, preventing logical memory-credit reuse. Normal EOF/pong closes reading and drains outputs; malformed/truncated/full-incomplete/output-oversize failures discard owned buffers, preserving earlier accepted phase effects and acknowledged external bytes. No I/O/world/storage dependency. Caller transport must bound admission, retries, deadlines and concurrent connections. JAVA_CONNECTION_ROADMAP.md maps separately required login/auth/compression/config/registry/play evidence and security/data dependencies; no unsupported release states are enabled.

## M13 callback transport integration

TransportDriver owns CandidateStream and fallibly reserved initialized read scratch, exposing stream inspection only. One drive shares process-frame/count budgets across all loops and separate read/write byte/operation quotas. Process-first ordering validates buffered frames before external writes; output writes precede new reads. Offered spans are clamped before callbacks; Pending blocks that direction for the remaining call. Positive reported writes acknowledge only the exposed front slice, preserving partial offsets. EOF routes through stream drain/truncation rules. Zero/oversized counts and callback faults abort owned buffers, retaining earlier valid acknowledged effects in reports. Callback cost/nonblocking discipline/actual OS effects remain external trust assumptions. No stdnet/listener/timers/world/storage integration. Next coherent server boundary is a bounded fair admitted-connection owner and subsequently authorized nonblocking socket mapping, alongside separately sourced login/config/play security/data contracts.

## M14 bounded connection owner

ConnectionManager owns fixed preallocated slots of driver and transport. Checked aggregate input/output/scratch/frame reservations and a separate conservative single-driver transient allowance precede admission. Generation handles reject stale access; rejected admission returns the transport. Round-robin sweeps visit each slot at most once, use caller event storage and clamp per-owner work against remaining aggregate credits. Explicit cancellation reports discard; closed owners retain capacity until retirement returns transport once. Allocator excess and external transport memory/callback cost are outside logical accounting. No OS close, clock, threads or runtime fairness claim is introduced. Next authorized slice is pure login codecs and a fail-closed in-memory authentication boundary from bounded parent-supplied layouts, with security negotiation still unsupported.

## M15 pure login boundary

Borrowed login payload codecs cover eleven bounded parent-supplied field layouts;
writers count and validate before fallible allocation. UUID bytes and profile
properties remain fields, not verified identities or signatures. Byte-array/rest
caps are original server resource limits; schema string/cookie/property caps are
recorded separately. Pure payloads carry no framing or encryption/compression.
LoginGate decodes hello then blocks authentication permanently until explicit
close. No API accepts unauthenticated success, disables online security or enters
configuration/play. Status transport still rejects login. Security primitives,
service identity verification, negotiated switch timing and prerequisites need
further evidence and reviewed dependencies. Derived-source agreement and compile
checks do not establish runtime or official schema compatibility.

## M16 connected generation

Public JavaSE25 Random/Math/JLS contracts guide independently authored integer
primitives; original draw budgets preserve state on failure. The random-column
terrain rule uses caller y bounds and opaque states with separate sample/draw/entry
caps, complete staging and canonical snapshots. A tighter editor cap applies before
generation; the resulting dirty owner connects edits, checkpoint tokens and bounded
point-cell motion. No vanilla pipeline, data, height, registry or physics is inferred.
See M16_GENERATION.md, M16_GENERATION_INTEGRATION.md and DEVELOPMENT_BLOCKERS.md.

## M17 resident generation and provider boundary

Session snapshot admission checks vacancy, aggregate capacity and editor validity before probing the host; existing records are rejected. The generation adapter clips staging capacity before allocation and installs a dirty resident only on validated absence. Explicit checkpoint/unload/finish custody is retained. The separate borrowed authentication seam validates request limits, exact attempt correlation and identity equality. It has no provider implementation, invocation or login-success consumer; availability and Verified flags are assertions. See M17_SESSION_GENERATION.md and M17_AUTH_CONTRACT.md.

## M18 connected scheduling and queued simulation

GenerationScheduler owns the session, reserved job slots and private staged snapshots. Process-local nonwrapping tokens separate job attempts; duplicates, staging entry limits and caller sample/draw credits gate work. Stage is synchronous; commit rechecks custody and uses a bounded fallible copy so failures retain staged work. Arbitrary mutable session access explicitly cancels all jobs first. A bounded command FIFO then submits to the existing resident step contract, retaining intent on whole-step rejection and consuming accepted individual outcomes. No automatic generation commit, checkpoint, server loop or login activation.

## M19 authoritative actors

Reserved slots own original position, bounded inventory and revision. Private process-owner/slot/generation handles reject retired/reused/foreign selection. Rejected admission returns complete incoming state; retirement returns it once. Exact revision and overflow preflight precede resident motion or inventory transfer. Returned failures preserve actor state; successful operations advance revision even for blocked/no-position-change movement. Actor and world custody remain separate: motion neither mutates world nor advances its step, and world checkpoint does not persist actors. No handle parsing, authentication or permissions.

## M20 intent-to-actor path

A fixed thirteen-byte original operation parser yields requested movement or same-actor transfer only. The host supplies private handle/revision binding externally. Reserved FIFO dispatch checks batch cap, step overflow, checked aggregate query credits, available operations and complete result reservation before effects. Accepted attempts execute serially; stale/failed actor operations emit outcomes and consume intent without rolling back earlier success. Fixed caller collision policy uses resident reads only. Original ID2 frame admission acknowledges only successful queue push, not actor success. No parsing-based identity, permission or authentic player binding is supplied.

## M23 executable source path

The opt-in status host connects std nonblocking TCP to ConnectionManager -> TransportDriver -> CandidateStream -> Java26_3StatusCandidate. It supplies fixed connection/buffer/work bounds, absolute connection expiry and timed admission-stop/grace/cancellation. This executable remains separate from simulation/world/gameplay. It recognizes status request/pong only and rejects login/transfer without invoking authentication. An actual Windows binary is compile evidence only; no observed client/server interoperability follows.

## M24 proposed recovery boundary

A future journal owner would retain bounded exact BEFORE/AFTER envelopes for at most two chunks plus actors, publish immutable create_new plan evidence before target changes, then record an exact-plan mark after observed AFTER state and required sync acknowledgements. Recovery would classify bounded evidence rather than silently replay or delete it. Current decoded HostStore reads and per-record generation commits do not implement exact raw identity or a journal; stronger directory acknowledgements are unavailable on the current Windows path. The proposal establishes no cross-record transaction or crash consistency.

## M25 pure journal boundary

Storage supplies original ILJP/ILJM borrowed codecs for at most two canonical chunks plus mandatory actors, bounded retained BEFORE/AFTER envelopes and exact next-generation validation. Integration consumes explicit raw observations and caller capability labels to classify identity and inspection needs; M21 partial receipts preserve visible failures and NotAttempted distinctions. Every decision blocks loading and flags the missing filesystem adapter. No discovery, write, deletion, replay, repair or owner mutation is implemented. Nested body validators allocate bounded temporary records; logical byte accounting is not a total heap or CPU deadline guarantee.

## M26 observation capability

A borrowed ObservationSession excludes other operations on its existing HostStore, selects generated chunk/actor/plan/mark paths, precharges bounded operation and byte credits and spends finite syscall-read credits including Interrupted. Private process-only session IDs bind immutable captured bytes or absence; recheck compares exact complete observations and retains current unknown/failure prefixes. It never validates game schemas or grants load/recovery rights. Publication capability is Unsupported on all platforms. No journal write, durable transaction issuance or atomic compare-and-replace exists. Original resident block interactions and a neighbor FIFO can progress independently, as proposed in M26_NEXT_GAMEPLAY.md.

## M27 resident interaction path

ResidentInteractions owns WorldSession and a reserved neighbor FIFO. Checked worst-case seven-per-command fanout and all adjacent coordinates precede the single ordered session step. Only actual changed writes append notices. Prefix drains reserve/charge work before resident queries and return at most one original support CAS proposal per notice without edits, loads or saves. Later explicit advances create further work; no recursive propagation occurs. Finish/cancellation preserve dirty ownership. Per-call and queue bounds do not prove global termination for repeated caller cycles. M28's separate reviewed design connects host grant/revocation admission to one filtered edit batch.

## M28 host-bound world editing

BoundBlockIntentQueue keeps pending grants unresolved until a synchronous immutable Actors/Bindings admission pass. All pending command fanout/coordinates and bounded staging/outcomes preflight precede effects. Live actor revision, actor-cell residency and original i64 Chebyshev reach filter one M27 world step, preserving serial CAS and original pending indices. Empty/all-invalid batches advance only dispatch metadata. Accepted per-intent failures spend conservative credits; whole rejection retains queue/world/notices/credits, though bounded readonly admission queries may already have occurred. Block edits change no actor state. Later support proposals require another explicit host-bound admission rather than inheriting authority from a notice.

## M29 host-shape observations

A private ShapeCatalog copies fully validated host AABBs for opaque states, with explicit empty mappings and typed unknown states. Cell-center segments use 1024 ticks/cell, per-axis delta <=65536 and a checked conservative bounding region <=4096 cells. Exact rational slabs select nearest hits with lexicographic cell/box and X/Y/Z face ties. Resident queries never load, edit or save. Whole region/max-box credits precede all reads; even off-segment missing candidates reject. M30 separately proposes current authority, private owner-bound proposals and complete reselection before explicit placement CAS.

## M30 explicit selected placement

Untrusted PlacementIntent carries only host token, expected actor revision and delta; trusted PlacementPolicy/catalog are separate. Readonly proposal checks actor authority/residency, segment/target reach, checked outward-face adjacency and host replaceability. Its private non-Clone state binds original intent, exact hit, catalog borrow, copied policy, target expectation and session owner. Consuming apply rejects foreign owner before debit, revalidates current grant/actor and full selection under exclusive world access, then calls one M27 CAS without refreshing expected target state. Preaccepted rejection returns proposal inline; read work stays spent, while accepted dispatch consumes action/proposal even for individual conflict. No actor/inventory mutation or post-effect result allocation occurs.

## M31 staged joint action

ItemPlacementPolicy separates host item/count/replacement rules from slot/token/revision/delta intent. M30's extracted readonly gate revalidates current authority/full geometry. Actor prepare_debit stages complete fallibly copied Inventory with exact stack/count and checked actor/global revisions. ResidentInteractions.prepare_changed stages a bounded target editor plus sequence/accounting and seven pre-reserved notices, accepting only changed exact CAS. Both guards retain direct exclusive refs; commits have no allocation/query/callback/returned error between live installations. Source staging caps4096 slots/entries apply to actual/prospective copies independently of ordinary resident policy. Existing BTree allocation remains precommit and may abort OOM. Dirty generations/partial disk receipts remain independent.
