# Java 26.3 completeness matrix

Statuses separate authored code, compilation, and user-owned runtime acceptance.
No row claims compatibility from compilation. Generic mutation infrastructure is
not a substitute for implementing Minecraft rules. Current authority forbids
automated runtime/unit/regression/oracle checks, so final parity acceptance must
remain pending even as implementation proceeds.

| Behavioral area | Implementation | Compile status | Runtime/26.3 acceptance |
| --- | --- | --- | --- |
| Exact release/protocol identity | Verified official metadata: protocol 777, world data version 5023; profile fails closed | Passed check/clippy; test source compiled only | Identity established; schemas/runtime compatibility unverified |
| Primitive VarInt/fixed-width/string encoding | Original bounded codecs | Passed check/clippy; test source compiled only | Historical generic spec only; policy differences unresolved |
| Uncompressed framing | Borrowed decoder, bounded encoder | Initial library/test source checked | Unverified; version limits unresolved |
| Compression/encryption/transport | Bounded original socket-free stream/driver/connection owner; compression/encryption and OS transport absent | M12-M14 compile/source evidence only | No network, fairness or liveness acceptance |
| Status/login/configuration/authentication | Opt-in handshake/status candidate; pure eleven-role login codecs and fail-closed authentication gate; login transport/authentication/transfer/configuration absent | M11-M15 compile/source evidence only | Derived layout agreement and original policies; no authenticated session or runtime acceptance; full profile disabled |
| Registries and data packs | Not implemented | N/A | Missing lawful release data provenance |
| Chunk coordinate and resident state ownership | Original resident store plus validated snapshot restore | Passed check/clippy; test source compiled only | Not a vanilla world implementation |
| Internal snapshot serialization | Bounded original ILCS v1 codec plus atomic decode/restore | M2 compile evidence in VALIDATION.md | No vanilla format or durability claim; assertions unexecuted |
| Uncompressed NBT structure/views | Borrowed bounded parser/views, named/unnamed modes and internal frame integration | M4 compile evidence in VALIDATION.md | Historical format only; release schema unverified |
| Modified UTF-8 | Bounded validation and canonical raw UTF-16 writer; fallible scalar inspection | M4 compile evidence in VALIDATION.md | Public encoding API based; not runtime/release acceptance proof |
| Original chunk NBT record | Strict paired reader/writer with atomic resident restore | M5 compile-only evidence in VALIDATION.md | No vanilla layout or durable file I/O; assertions unexecuted |
| Original host persistence/edit checkpoints | Bounded trusted-root ILCF store, generation checks, one-chunk editor and checkpoint/reload boundary | M6 compile-only evidence | Windows directory sync unconfirmed; runtime/crash recovery unproved; no vanilla mapping |
| Original bounded host lifecycle | One resident editor; load/create exclusivity, explicit dirty-discard and returned shutdown ownership | M7 compile-only evidence | No automatic save/cleanup; dropping owner/process still loses RAM; no Java packet mapping |
| Original operator application | Bounded status/create/load/edit/checkpoint/unload grammar and ordered outcomes | M8 compile-only evidence | Caller-owned library boundary, no executable/server/Minecraft command mapping |
| Vanilla region/persistence/recovery | Not implemented | N/A | Missing format/recovery implementation |
| Java numeric/random primitives | Original public-spec Random48, bounded nextInt/nextLong and i32 floorDiv/floorMod | M16 compile/source evidence only | API rules scoped; no Java runtime or game generator equivalence observed |
| Terrain/noise/biomes/structures/lighting | Bounded original random-column test terrain and staged dirty editor; vanilla pipeline absent | M16 compile/source evidence only | Missing release pipeline, lawful data and runtime acceptance |
| Tick ordering and block mutation infrastructure | Original ordered commands plus bounded FIFO | Passed check/clippy; test source compiled only | Not Minecraft tick rules |
| Movement/collision/physics/prediction | Original bounded integer-cell point motion and resident-query wrapper; Java physics/prediction absent | M10 compile-only evidence | No AABB/gravity/velocity/tick/player parity; opaque caller collision policy |
| Inventory transaction infrastructure | Original bounded transfer implemented | Passed check/clippy; test source compiled only | Not Minecraft item/container rules |
| Items/crafting/loot/recipes | Not implemented | N/A | Missing lawful data and rules |
| Entities/AI/combat/spawning | Not implemented | N/A | Missing |
| Scheduled/random ticks/redstone/fluids | Not implemented | N/A | Missing |
| Commands/permissions/chat/scoreboard | Not implemented | N/A | Missing |
| Dimensions/weather/time/world border | Not implemented | N/A | Missing |
| Client-visible sounds/particles/UI | Not implemented | N/A | Missing |
| Bedrock adapter/shared simulation mapping | Planned after Java slices | N/A | Missing |
| Original mod API | Planned after stable domain contracts | N/A | Missing |

Complete means all claimed supported areas have release-specific documented
contracts, integrated implementation, reviewed provenance, compile evidence and
owner-supplied runtime acceptance. Unsupported areas remain visible here. No
blanket claim that all Java behavior is supported may be made from this matrix.

## End-to-end connection and parity blockers

| Requested path | Current boundary | Missing evidence/implementation |
| --- | --- | --- |
| Java client TCP connection/status | Generic frames and caller-profiled experimental session only | Socket lifecycle/receive/output budgets plus verified26.3 state/direction IDs, fields and acceptance limits; no supported profile |
| Login/authentication/encryption | Absent | Exact login schemas/state transitions, authentication/session contract, vetted crypto dependencies and bounded failure behavior |
| Configuration to play | Absent | Registry/data-pack provenance, configuration negotiation/acknowledgement and exact play transition/packet mappings |
| Visible world/chunks and interaction | Original opaque states and internal file records only | Lawful registry mapping, release chunk encoding/lighting/entity schemas and gameplay rules; original IDs/files cannot be sent as vanilla |
| Java terrain/biomes/structures | Absent | Verified seed/random/numerical/generation contracts and lawful data; authored sparse storage is not world generation |
| 1:1 acceptance | Compile/source evidence only | Owner-run exact-release scenarios with matched initial state and full observable comparison; no blanket parity from finite coverage |

M7 lifecycle and M8 operator application connect original create/load/edit/
checkpoint/unload/status without guessed Java schemas. Full input validation and
bounded result reservation precede actions; accepted batches then execute serially
with explicit outcomes. The library supplies no runnable server or client surface.

Next precise authorized milestone M9: bounded two-chunk world sessions with edits
across horizontal boundaries, per-chunk revisions/generations/dirty flags and
independent checkpoint reports. Refuse dirty eviction, preflight capacity, and
preserve earlier visible commits if a later chunk save fails. Multi-chunk commits
must not be called atomic. Release connection/login/configuration/play/worldgen
blockers above remain unresolved, and runtime/filesystem/crash acceptance remains
owner-controlled. No unverified Java or Bedrock profile activates.

## M9 progress and concrete blockers

Two-resident ownership, cross-boundary edit routing, aggregate bounds and independent checkpoint outcomes are authored. Eight new fixture bodies compile only. Required Java handshake/status/login/configuration/play fields and source-access results are enumerated in PACKET_EVIDENCE_LEDGER.md. Required numeric/random/noise/terrain/feature algorithms, data rights and priorities are enumerated in WORLDGEN_REQUIREMENTS.md. No Minecraft packet, registry or worldgen mapping follows from session code. Next coherent milestone is bounded point movement/collision using resident block queries, explicitly original policy rather than Java physics.

## M10 original gameplay progress

Bounded point motion now consumes actual resident chunk queries and preserves actor state on query/arithmetic/bounds failures. It performs no chunk load, edit, save or step mutation. Eight pure plus four connected authored fixtures compile only; behavior remains unverified. The generated packet reference candidate is not official/complete/rights clearance. Parent can provide permitted bounded pinned handshake/status field excerpts and conflicts for the next Java slice; release profile resolution remains disabled. Worldgen algorithms/data and entity physics remain separate unresolved requirements.

## M11 candidate scope

An explicit constructor now pins bounded reference-backed handshake/status layouts with UTF16/UTF8 caps and modern selectors, without resolving a full release profile. Eight new authored candidate fixture bodies compile only. General Target selection remains EvidenceRequired. Value echo, strict protocol matching/order/JSONsubset/malformed rejection and close-after-pong are original policies, not observedJava26.3 behavior. No sockets/authentication/login/transfer/legacy/configuration/play support. Next coherent Java milestone separates caller-owned bounded stream accumulation from this one-frame parser, handling fragment/coalescence/backpressure and logicalclosure under explicit read/write byte/frame/work limits; compression/encryption remain separate future contracts. Source references retain derivation/rights/consistency gaps; owner runtime acceptance remains separately unverified.

## M12 transport seam and next dependencies

Fragment/coalescence handling, caller work budgets, output backpressure/front acknowledgements, EOF and explicit drain/fatal-close policy now exist as an original in-memory candidate stream. No sockets/timeouts/network acceptance. JAVA_CONNECTION_ROADMAP.md provides exact packet evidence categories and reviewed-crypto/service/privacy/compression/registry/data dependencies for original login->configuration->play. Candidate status remains opt-in; general profile selection disabled. Next socket-free callback driver must clamp offered bytes, count pending/error operations, preserve partial write offsets and share frame budgets across read/process/write loops.

## M13 driver integration and remaining gates

Socket-free read/process/write callback integration now shares per-call frame/work and IO operation/byte credits, clamps offered spans, tracks Pending and partial acknowledgement, and reports EOF/fault/drain. This supplies no OS networking, deadlines, connection admission, auth, compression, full packet profile or runtime acceptance. JAVA_CONNECTION_ROADMAP remains the concrete parallel sourcing plan. Next unblocked transport milestone is bounded/fair multi-connection admission/retirement and global/per-owner work accounting; actual listener/socket behavior remains separately unverified and unauthorized to run. No broad compatibility claim.

## M14 ownership progress

Fixed-slot admission, checked aggregate buffer/work caps, rotating sweep starts and
explicit cancel/closed retirement now compose the candidate transport seam. Ten
new authored fixtures compile only. No timers or OS sockets; fairness/liveness and
network compatibility remain unverified. The next authorized milestone is bounded
pure login codecs and a fail-closed authentication boundary from parent-supplied
pinned derived layouts. Crypto/session-service/negotiation/configuration/play gates
remain unresolved and unsupported; no offline shortcut enables login.

## M15 login codec progress and next gates

Pure eleven-role payload codecs and a borrowed claimed-hello gate now compile as
original bounded infrastructure. LoginGate stops at AuthenticationBlocked and has
no success/bypass transition. Existing status transport rejects login. Clientbound
Finished/compression fields encode only; signatures/identities/JSON/Identifier
semantics and negotiated security installation remain unverified or absent.
M15_LOGIN_EVIDENCE records exact parent custody, shared-derived-source limitations,
field caps and weaker prose facts. Next authenticated vertical slice requires
RSA/key/challenge/digest/session-service/identity-binding evidence and reviewed
crypto/TLS dependencies plus exact flush/switch/prerequisite ordering. Further pure
compression envelope work can proceed only under explicit original bounds and
separate evidence, without activating a network login or weakening online mode.

## M16 scope and safe progress

Public-spec Java numeric arithmetic and original bounded column terrain now connect
to dirty resident editing/checkpoint tokens and original collision queries. Twelve
new fixture bodies compile only. No Java runtime, game data or vanilla-generation
pipeline is used. DEVELOPMENT_BLOCKERS.md separates user-run acceptance/data
permission from developer evidence gaps and safe work; no further proceed is needed.
Next connected milestone installs staged generation into WorldSession with aggregate
capacity/conflict checks, while pure auth-provider assertions remain fail-closed.

## M17 scope

Staged original generation now enters WorldSession under aggregate limits and existing-record rejection. Six connected source fixtures cover motion/edit/checkpoint/reload and failure custody. Pure provider planning/correlation has four source fixtures and leaves authentication blocked. No runtime, service or vanilla behavior evidence follows. Next safe slice: bounded deterministic generation scheduling/cancellation with caller work credits; modern auth and configuration/play still need developer evidence.

## M18 scope

Bounded generation staging/commit/cancellation now owns the resident lifecycle. Tokens reject stale/foreign jobs, constructor and finish errors retain the complete owner, and duplicate/capacity/budget rejection is explicit. Resident command FIFO connects generated terrain to ordered edits under the existing per-command outcome contract. Original policies and source/compile evidence do not establish runtime correctness, persistence or vanilla/gameplay parity. Next safe work includes bounded actor/intent custody over existing movement/inventory contracts; release rules require separate evidence.

## M19 scope

Bounded authoritative actor ownership now connects original resident point movement and inventory transfer. Six independent source fixtures compile only. No actor persistence, entity/gameplay packet mapping, vanilla physics, network identity or permission system is claimed. Original success-revision policy rejects duplicate old-revision attempts. M20 is being authored separately as bounded requested-intent parsing/dispatch; it is not exported or included in M19.

## M20 scope

Connected generated-terrain/actor/intent/movement/inventory behavior now has a bounded original queue, independent work reservations and explicit ordered outcomes. Nine dispatcher and two frame source fixtures compile only. Whole-batch rejection retains state; successful admission is pending intent and can later fail stale actor validation. Real network authority, actor persistence, vanilla physics/entity rules and release packet semantics remain absent. Source/compile checks establish none of those runtime properties.

## M21 and M22 scope

Original actor snapshot/restore and ordered world/actor checkpoints now report per-record partial commits; there is no cross-record atomic transaction, crash qualification or Minecraft save schema. Fresh restored actor owners invalidate old handles and bindings. Host-issued binding tokens are checked at each synchronous FIFO dispatch; revocation/disconnect and regrant invalidate queued old authority. The direct M20 handle queue remains trusted internal work and supplies no player revocation contract. Actual online authentication, permissions integrated with release lifecycle, Java26.3 gameplay and Bedrock mapping remain absent and unverified.

## M23 scope

A compiled opt-in status-only executable now connects bounded protocol owners to nonblocking std TCP source. Default/help/config rejection precede listening; literal loopback and fixed work/connection/buffer/lifetime bounds are explicit. Timed cleanup allows existing request processing for bounded grace, then cancels pending owners. No socket, callback, executable, client or fixture was executed. Status acceptance, OS timing/cleanup, gameplay/authentication and Java/Bedrock compatibility remain unverified. This closes the library-only status source gap without adding a runnable gameplay server.

## M25 scope

Pure bounded journal representation, complete raw identity validation and recovery-decision planning are implemented, including M21 partial receipts. Thirteen prospective fixture bodies compile; none ran. All outcomes retain evidence/dirty owners and block loading until the filesystem adapter exists. No journal publication, durable namespace issuance, recovery execution, atomicity, crash consistency or Java/Bedrock behavior is established. M23 source and built executable remain unchanged and unrun.

## M26 scope

Filesystem raw observation/recheck source now exists under the existing cooperating-writer lock; five prospective fixture bodies compile only. Capture/recheck I/O has never executed. Generated names, finite read attempts, retained failure prefixes and private same-session matching are source contracts. Exact equality is not codec validity, durable publication or recovery authority. The mutation/recovery adapter remains absent; unsupported capability leaves M25 loading blocked. Block interaction/neighbor scheduling is the recommended independent gameplay milestone, currently design only.

## M27 scope

Original resident block dependencies now connect generated terrain, ordered edits, neighbor observations, dirty tokens and point motion through a bounded owning layer. Eight fixture bodies compile only. Read-only support proposals do not edit, perform I/O or authorize a caller. Expected-state CAS handles stale proposals on later submission. Pending notices block owner finish; empty finish returns the dirty WorldSession to its own finish gate. Actor authority remains external until M28; no vanilla rules, light/fluid, geometry or authenticated gameplay compatibility follows.

## M28 scope

Current host grants and revocation now gate original resident block CAS through bounded pending custody. World dirty state and changed-only neighbor notices remain owned by M27. Eight independent fixtures compile only, including revoked queued support proposals and mixed live/revoked serial edits. Actor inventory/revision is not changed by this path; it is not a survival/block-breaking implementation, permission engine or authenticated network mode. Expected world CAS and current actor revision remain distinct checks. Real auth, vanilla behavior, runtime acceptance and unsupported filesystem recovery remain unchanged.

## M29 scope

Original bounded selection geometry and host shape ownership now exist. Eight authored fixture bodies compile only; no geometry query has executed. Opaque states never infer shapes. Empty mapped shapes, missing mappings and unavailable residents are distinct. Fixed cell-center origin and conservative whole bounding-volume inspection are original policies; long diagonal queries can exceed the volume cap even below the delta cap. Collision occupancy, eye position, block tags, packet mapping and vanilla ray/shape parity remain absent. M30 is requirements only at this milestone.

## M30 scope

Original selected placement now connects validated host shapes to live grant/revision checks and explicit CAS with owner-bound proposal custody. Eight prospective connected bodies compile only. Revocation or changed complete hit refuses action; an empty-shape target state change can produce ordinary captured-expectation CAS conflict. Changed writes alone dirty world and add seven notices. Inventory, actor revisions and grants are unchanged. No survival item cost, body collision, multi-block rule, Minecraft shape provenance, authenticated play or vanilla placement parity follows. A joint actor/world mutation contract is needed for inventory-consuming placement.

## M31 scope

Original positive-item-cost placement now stages both inventory and world candidates before either owner changes. Conflicts/no-change and preparation failures preserve live owners, metadata/notices and proposal custody; spent read/stage work is retained. Successful changed commit advances both dirty revisions once and clears a fully consumed slot. Eight connected and four private boundary bodies compile only. This is source-level returned-error in-memory atomicity, not crash/process/OOM or disk atomicity. Vanilla item/shape/survival rules and authentication remain unverified/blocked.

## M32 scope

Bounded serial joint placement now preserves original request and failed proposal custody, current per-request authority/revisions and earlier successful effects. Eight new source bodies compile only. No batch rollback, actor-body overlap policy, vanilla shape/item rules, authentication or disk atomicity is established.

## M33 scope

Original immutable body geometry, bounded readonly overlap/contact checks and occupied joint placement are implemented. Missing mappings fail closed; empty mappings are explicit nonblocking policy. Nine source bodies compile only. Object-size/count assertions and static compiler allocation review establish no runtime stack, vanilla body-rule, authenticated play or disk-atomicity guarantee.

## M34 scope

Serial occupied placement now captures current owner revisions after earlier commits, preallocates all result custody and preserves failed action proposals. Six source bodies compile only. Body-aware movement, cross-actor motion collisions, support/multi-block rules and vanilla geometry remain absent; auth/recovery gates unchanged.
