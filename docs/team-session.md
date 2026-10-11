# M1 experimental session delivery

`ironleaf-java` implements one bounded in-memory handshake/status exchange.
`Session::new_experimental` validates the caller's `ExperimentalSchema` and copies
it into private session state. `new_for_target(Java26_3)` fails with
`EvidenceRequired`; there are no built-in release numbers or packet IDs.
The lead-owned `profile.rs` was read but not modified.

`receive(input, StatusInfo)` handles one uncompressed frame and returns its
consumed byte count plus an event. Handshake address data borrows the input and
is not retained. Response and pong events own fully framed byte vectors. The
caller controls buffering, sending and disconnection; there are no sockets,
timeouts, compression, encryption, authentication or gameplay.

## Bounds and atomicity

- The only accepted sequence is handshake -> status request -> ping -> closed.
  Each packet's complete payload is validated, including trailing-byte rejection.
  Ping echoes exactly one big-endian signed 64-bit value. Closed sessions reject
  further input. Partial transport input returns `Ok(None)` in open phases;
  incomplete fields inside a complete frame are errors.
- Every error and partial frame leaves phase unchanged. JSON counting, fallible
  reservations, payload construction and framed response construction finish
  before the phase commits. Allocation failure is mapped through `WireError`;
  allocator failure has no runtime injection evidence in this compile-only task.
- Protocol number must exactly match the supplied schema, including status.
  This deliberately rejects the historical status convention of using -1 or a
  mismatched protocol to discover server versions. Unsupported login and unknown
  selectors are explicit errors with no phase commit. These are original policy.
- Address UTF-8 byte and UTF-16 unit caps come from the schema. Invalid UTF-8 is
  rejected; hostnames, IP syntax, embedded NUL and port values are not otherwise
  interpreted. No historical address cap is silently built into a release.
- Status input consists of description/version strings and unsigned online/max
  counts; online greater than maximum is rejected as original application policy.
  Each input text and the complete escaped JSON obey independent schema byte and
  UTF-16 unit caps. Text is emitted inside a plain text chat object, with an empty
  player sample array and no favicon, fabricated player identities or raw JSON.
- Quote and backslash are escaped; every U+0000..U+001F control becomes a six-byte
  JSON Unicode escape. Other valid Unicode remains UTF-8; supplementary characters
  count as two UTF-16 units. No normalization or slash escaping is necessary.
  Numeric output uses independently authored stack-buffer decimal encoding.
- A count-only escaping pass checks final JSON caps and, for session responses,
  the string prefix, packet ID, body byte cap and frame-prefix cap before any
  output allocation. The second identical pass fills one fallible exact
  reservation. Payload and frame use fallible exact reservations too. Temporary
  JSON and payload buffers coexist briefly; allocator capacity rounding is not a
  hard resident-memory quota. CPU work is bounded by caller caps; callers must
  select operationally reasonable caps and bound incoming transport buffers.

## Source evidence and provenance

Read current original wire/session source, the team contract, and the frozen
schema API. No Pumpkin source, decompiled implementation, JARs, extracted assets,
generated registries or captured client data was read/imported. Prior project
Pumpkin exposure remains acknowledged in [PROVENANCE.md](PROVENANCE.md); there
is no legal clean-room claim.

Public format descriptions consulted on 2026-10-11:

- [wiki.vg historical Handshake, maintained by #mcdevs, archived by c4k3](https://c4k3.github.io/wiki.vg/Protocol.html#Handshake)
  describes protocol VarInt, byte-prefixed address, unsigned short port and
  next-state VarInt.
- [wiki.vg historical Server List Ping](https://c4k3.github.io/wiki.vg/Server_List_Ping.html)
  describes empty request, JSON response, status fields, empty samples and
  echoed long ping/pong. Example implementation links were not opened. Its JSON
  field description informed the original builder; no example JSON text or
  implementation code was copied. #mcdevs attribution is retained here.

These historical pages are not Java 26.3 evidence. UTF-16 measurement and
exact-match sequencing are explicit team/application policies. Synthetic test
profile values do not correspond to any asserted release.

Test source covers synthetic schema validation and unresolved target, fragmented
and coalesced frames, full exchange, echo extremes, ordering, login/protocol
rejection, malformed UTF-8, truncated fields, trailing fields, address/text caps,
count validation, JSON escaping and exact outgoing caps, and frame-prefix/body
preflight rejection with unchanged phase. Test bodies were not run. Compilation
is delegated to integration; no runtime compatibility evidence is claimed.

## M2 research addendum

[M2_PROTOCOL_RESEARCH.md](M2_PROTOCOL_RESEARCH.md) records the official release
announcement, release schema evidence requirements, unresolved fields/IDs/limits
and a proposed later human status-only observation scenario. The 26.3 release
announcement supplies no client handshake/status schema, and its management
protocol changes are outside this session. RFC 8259 supplies JSON syntax evidence
only. The Minecraft Wiki protocol page could not be verified due to access limits.

M2 search results incidentally exposed a Pumpkin conceptual networking snippet
and a decompiled-class hit with a few package/import lines. Neither page was
opened, no full implementation was reviewed, and the snippets were not used or
copied. This updates the exposure record for research after the M1 implementation;
it does not change M1 authorship. No release profile was enabled or code modified.

Read-only M2 review found no blocking bounds issue in the world's original
snapshot codec: input byte count, decoded entry count, checked exact size and
canonical entries are validated with fallible staging allocation and no live
mutation. Lead-owned release identity metadata is separate from the still
unresolved packet profile. Details and limitations are in the research report.

## M3 format evidence addendum

[M3_PROTOCOL_RESEARCH.md](M3_PROTOCOL_RESEARCH.md) distinguishes historical named
NBT file structure, caller-selected experimental unnamed network mode and raw
u16-length text bytes. Oracle's Java 25 modified UTF-8 API documents why standard
UTF-8 cannot be inferred solely from a generic NBT description; it supplies no
Minecraft release linkage. Strict negative-list rejection differs from historical
empty/negative-list permissiveness. Java 26.3 packet IDs, selectors, fields and
limits remain unresolved. Only known public URLs were retrieved; no broad
searches or runtime checks occurred in M3.

Read-only review of the original NBT scanner and synthetic test source found no
blocking bounds/transactionality issue. Root-inclusive recursion has a hard 64
ceiling; input, tags, collections and raw strings have separate caps. Prefix and
exact-buffer modes are explicit. Strict list policies and experimental unnamed
root acceptance remain compatibility limits, not release evidence.

## M4 text and typed-view evidence addendum

[M4_PROTOCOL_RESEARCH.md](M4_PROTOCOL_RESEARCH.md) separates canonical modified
UTF-8 encoding from the wider byte-group acceptance documented by Oracle
DataInput.readUTF. Both preserve UTF-16 units; optional scalar conversion exposes
unpaired-surrogate errors without replacement. Typed raw-name lookup preserves
physical order and duplicate entries, with no inferred normalization or Minecraft
duplicate-key rule. These API contracts still establish no Java 26.3 NBT use or
handshake/status schema. No broad searches, compiler or runtime checks occurred.

Read-only M4 text/view review found no blocking algorithm finding. Prefixed text
validation commits reader state only on complete success; error offsets exclude
the u16 prefix, and documented original error precedence distinguishes limits
from malformed groups. Private typed containers follow full structural validation
and preserve absolute depth. Unit equality and raw-name lookup remain separate.
A minor UTF-16 documentation wording clarification was sent to the lead; detailed
review evidence and limits are in M4_PROTOCOL_RESEARCH.md.

## M5 writer/record evidence addendum

[M5_PROTOCOL_RESEARCH.md](M5_PROTOCOL_RESEARCH.md) cites Oracle's canonical
writeUTF encoding and u16 byte-prefix contract. Writing preserved UTF-16 units
normalizes accepted compatible overlong/raw-NUL bytes explicitly; it promises
unit roundtrip rather than arbitrary byte roundtrip. The small Ironleaf chunk NBT
record is original schema with opaque state IDs. Near-term work should connect
that record to host-native atomic persistence and a bounded original gameplay
slice; release packet fields remain unproven. No broad searches or runtime checks
occurred in M5.

Read-only M5 writer/record/integration review found no blocking production issue.
Text and record writers complete policy/size/capacity preflight before mutation;
record decoding is bounded before staged allocation and precedes world restore.
A duplicate-field test offset was reported and corrected by its owning worker,
then verified in source. No tests ran; detailed extents and review limits are in
M5_PROTOCOL_RESEARCH.md.

## M6 persistence evidence and review addendum

[M6_PERSISTENCE_REVIEW.md](M6_PERSISTENCE_REVIEW.md) records primary Rust and
Microsoft API prose, accessible Linux manual excerpts and failed full-page/POSIX
fetches. It separates visible replacement from directory synchronization and
requires a trusted stable local root with cooperating writers. Windows directory
durability remains unconfirmed. Rename errors require reconciliation on unverified
filesystems; errors before rename invocation preserve the target within scope.
Stale locks and orphan temporary files require manual recovery. Neither source
review nor API acknowledgement is universal crash or power-loss evidence.

Read-only host/editor/checkpoint source and authored fixture review found no
blocking production algorithm issue under those limits. Complete envelope and
record validation precede generation comparison; encoding precedes file creation;
private token metadata and snapshot equality validate before I/O. Successful
visibility advances generation, while unconfirmed durability keeps dirty state.
The lead identified and the owner narrowed rename-error wording, verified here.
Host fixture source covers corruption, bounds, locks, stale temps, generation
overflow and Unix symlinks; editor/integration fixtures cover stale token/content,
edit boundaries, acknowledgement and reopen. No fixture, filesystem scenario,
compiler or runtime was executed by this worker. Packet/registry/Anvil release
schema evidence remains unresolved and no Java 26.3 profile was enabled.

## M7 lifecycle review addendum

[M7_LIFECYCLE_REVIEW.md](M7_LIFECYCLE_REVIEW.md) records read-only review of the
frozen one-resident lifecycle and its six fixture bodies. No final algorithm or
fixture blocker remains. Occupied load/create rejects before I/O; require-clean
unload preserves dirty state; explicit discard reports without deleting files.
Blocked consuming finish returns the entire lifecycle and lock, but callers must
retain that result: ignored values, Rust drop and process termination remain
capable of losing in-memory edits. Unconfirmed checkpoint visibility preserves
dirty status; loaded clean status never retroactively confirms directory sync.

An in-progress load/error-wrapper mismatch was coordinated with source and test
owners; final direct Host/Edit mappings match fixture expectations. No tests,
filesystem scenarios, compiler or runtime were executed by this worker. Release
connection/login/configuration/play/world-generation/persistence gaps remain
explicit. The proposed M8 boundary is a strictly bounded raw-line native operator
application composing the original slice, with no unverified Minecraft packets.

## M8 operator review addendum

[M8_OPERATOR_REVIEW.md](M8_OPERATOR_REVIEW.md) records read-only review of the
bounded operator library parser/runner, five parser fixtures, four runner fixtures
and two connected raw-input fixtures. No source blocker remains. Complete input
validation and actual-count fallible reservations precede mutation. Accepted
commands execute serially with indexed results and continued per-command errors;
the batch is not transactional. Invalid suffixes prevent all supplied operations.
Fresh checkpoint tokens, explicit clean/discard unload and borrowed lifecycle
ownership preserve existing contracts; finish remains a separate caller operation.

No compiler, test body, filesystem scenario, process, server or runtime was
executed by this reviewer. Release data/schema/runtime gaps and Windows directory
uncertainty remain explicit. M9's next original slice is a bounded two-chunk
session with cross-boundary edits and independent per-chunk checkpoint reports,
not a whole-world transaction or inferred Minecraft support.

## M9 session and packet evidence addendum

[M9_SESSION_REVIEW.md](M9_SESSION_REVIEW.md) records read-only review of sorted
bounded two-chunk ownership, aggregate accounting, global-step preflight, routed
edits and independent partial-commit reporting. Seven independent fixtures and
one connected original-frame fixture were inspected without execution. No final
source blocker remains; a misleading temp-blocker test name was corrected and
verified. Dirty shutdown returns the complete session, while ignored/drop/kill
limitations and Windows directory uncertainty remain explicit.

[PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md) records exact source URLs,
retrieval status/date and historical field facts versus concrete Java 26.3 packet
requirements. The accessible #mcdevs archive targets 1.12.2; both current Wiki
pages failed retrieval. Public pseudocode/example exposure is acknowledged with
no copying/translation/import. Parent community-schema research is recorded only
as pending verification, with no adopted packet facts. No compiler, test body,
filesystem scenario, client/server or runtime ran. M10's next original point-actor
sweep is not Minecraft physics; world-generation math/data/source requirements
remain separately actionable and no release profile is enabled.

## M10 movement and narrow reference addendum

[M10_MOVEMENT_REVIEW.md](M10_MOVEMENT_REVIEW.md) records read-only primitive,
session wrapper/module and eight pure plus four connected fixture reviews. No
source blocker remains. Distance/endpoints preflight before callbacks; every
query has an independent cap; staged X/Y/Z point sweeps commit the actor only on
success. Callback effects are not rolled back. Session reads change no world,
revision, global step, residency or persistence. This is original integer point
policy, not Minecraft physics or collision shapes. No tests/runtime/compiler ran.

The packet ledger's M10 addendum records parent-authorized limited factual
reference lookup at pinned public protocol prose and a secondary PR conversation.
Bytecode/data derivation, MIT/underlying-rights limits, stale counts and incidental
derived-method prose exposure are explicit. No full JSON/source implementation
was imported/copied/translated. Candidate intention/frame facts do not enable
26.3. Next narrow gate requires parent-provided permitted bounded handshake/status
field excerpts, provenance and selector/limit policy resolution; runtime remains
separately authorized and login/configuration/play/worldgen remain outside it.

## M11 handshake/status candidate review addendum

[M11_HANDSHAKE_STATUS.md](M11_HANDSHAKE_STATUS.md) records parent-provided bounded
pinned field/encoding evidence and read-only review of the opt-in candidate,
private transfer-selector route and eight fixture bodies. No final source blocker.
The candidate pins directional IDs, metadata777, UTF-16/byte string caps and
three-byte framing; login/transfer are explicit unsupported errors and legacy
handling is absent. Generic target resolution remains evidence-blocked. Strict
protocol/order, structured JSON/count/sample subset, echo and closure remain
original policies, not independently verified release behavior.

The ledger distinguishes retrieved prose from parent-provided JSON locators and
secondary cross-check, without guessed primary directory URLs or full schema
imports. Bytecode/data derivation, shared provenance, rights limits and stale prose
remain explicit; small factual lookup is not dataset permission. No production
edits were made by this worker and no compiler, test, traffic capture, client/server
or runtime was executed. Login/authentication/configuration/play/worldgen and
actual network interoperability remain outside this milestone.

## M12 bounded stream and connection roadmap addendum

[M12_STREAM_REVIEW.md](M12_STREAM_REVIEW.md) records independent read-only review
of the socket-free candidate stream, module export and ten authored fixture
bodies. No source blocker remains. Candidate/input commit follows actual retained
queue credit; partial acknowledgement refunds credit only at whole-frame pop.
Normal EOF/pong drain differs from fatal discard. Earlier accepted frames and
external acknowledgements are not rolled back. Zero-budget EOF deferral,
header-versus-payload error precedence, temporary response allocation and caller
retry/work/concurrency limits are explicit. No compiler/test/runtime/I/O scenario
or new schema fetch was performed by this worker.

[JAVA_CONNECTION_ROADMAP.md](JAVA_CONNECTION_ROADMAP.md) maps finite LOGIN,
CONFIGURATION and PLAY schema/transition gates, reviewed authentication/crypto/
service/privacy dependencies, absolute compression work/allocation budgets and
lawful exact-release registry/dimension/item/block/chunk/light data requirements.
These can advance alongside transport, but no packet numbers or crypto parameters
are guessed and no implementation/data/service admission is authorized by the
map. Broad target resolution and actual connection/login/play/worldgen parity
remain unsupported; bounded candidate status is a separate evidence scope.

## M13 bounded callback driver review addendum

[M13_DRIVER_REVIEW.md](M13_DRIVER_REVIEW.md) records independent read-only review
of driver production/module/contract and ten scripted fixture bodies. No source
blocker or required fixture correction remains. Whole-call frame count/byte
credit and separate read/write operation/byte caps are preserved across loops;
offered spans are clamped and actual successful writes alone advance output.
Pending suppresses a direction for that turn, backpressure suppresses reads,
normal EOF drains and fatal faults abort owned buffers. Earlier admitted frames,
callback reads and acknowledged external output cannot be rolled back.

The roadmap transport paragraph now identifies a bounded connection manager
with admission/fairness/deadlines/retirement, followed by separately authorized
host nonblocking socket integration. Authentication/schema/lawful-data gates
remain unchanged and can progress in parallel. No socket, test, callback,
filesystem scenario, runtime, compiler, installation or new schema fetch was
performed by this worker; scripted source and compilation cannot establish an
actual Java connection, login/configuration/play or security compatibility.

## M14 connection ownership review addendum

[M14_CONNECTIONS_REVIEW.md](M14_CONNECTIONS_REVIEW.md) records independent
read-only manager/module/contract, cancellation and ten scripted fixture reviews.
No source blocker or required fixture correction remains. Checked aggregate
logical resident reservations precede allocation; separate serial transient
allowance is explicit, excluding allocator/descriptor/caller/transport overhead.
Every local credit clamps to remaining global credit. Slot visits are bounded;
full cycles rotate the next first opportunity and partial cycles resume at the
next slot, without claiming wall-time fairness or equal throughput.

Rejected admission returns the supplied transport. Manager-local slot/generation
handles reject stale owners; they are forgeable and not cross-manager identity.
Explicit cancellation clears buffered logical credits, while closed/draining
custody persists until permitted retirement returns the transport once. Generation
overflow permanently exhausts a slot. Event/discard-counter preflight precedes
cursor/callback mutation; only the reported event prefix is fresh.

No compiler, test/callback/runtime, network/filesystem scenario, installation or
new schema retrieval occurred in this worker's review. Parent steering selects
M15 bounded login codecs with fail-closed transitions, replacing the deadline
proposal; deadlines/host sockets and authentication/configuration/play/lawful-data
compatibility remain separate gates. Source-only fixtures cannot prove runtime
fairness, allocation failure or transport interoperability.

## M15 finite login evidence and fail-closed review addendum

[M15_LOGIN_EVIDENCE.md](M15_LOGIN_EVIDENCE.md) and the packet ledger addendum
record parent/team-relayed eleven directional layouts at the same pinned derived
references, separate primitive/cap evidence and unresolved security/transition
prose. No full schema or implementation was fetched/imported by this worker;
agreement is not independent official evidence or underlying-data permission.
Mandatory Finished session UUID, no guessed key512 bound, and Identifier/JSON
syntax limits are explicit.

[M15_LOGIN_REVIEW.md](M15_LOGIN_REVIEW.md) records independent read-only codecs,
module/gate/contract and eleven codec plus three gate fixture bodies. No source
blocker or required fixture correction remains. Decode borrows exact bounded
payloads without heap allocation; properties use private fixed16 storage. Encoding
preflights complete checked length/field limits before fallible actual reservation.
Nonzero Boolean decode/canonical output normalize bytes intentionally. Debug
redacts codec and Hello field content; caller field access/logging stays external.

LoginGate accepts only a parsed untrusted Hello claim and commits to
AuthenticationBlocked, with no bypass/success/reset/offline transition. Finished
and Compression encoders cannot authorize login completion or security install.
General/status login rejection remains. No compiler/test/callback/runtime,
authentication service, crypto/dependency adoption or new schema retrieval was
performed by this worker. Authentication/configuration/play, negotiation/order,
lawful registries/world data and actual compatibility remain separate gates.

## M17 pure provider contract addendum

Protocol team independently authored `auth_contract.rs` and
[M17_AUTH_CONTRACT.md](M17_AUTH_CONTRACT.md) from the parent's frozen requirements.
Lead/world/simulation read-only source reviews found no required correction.
Borrowed requests/responses have independent field bounds and manager-local
nonzero generation/attempt correlation. Exact name bytes/UUID equality is original
strict policy, with case/online binding unresolved. Private CheckedProviderClaim
represents shape/correlation only, without any LoginGate consumer.

All ten evidence requirements default Unverified; Verified and provider verdicts
remain caller/provider assertions, not authentication/release proof or permission.
Provider methods are declarations without implementation or production invocation.
Opaque context is bounded but not echoed/cryptographically checked. External
provider memory/I/O/work/concurrency/retry budgets are separate obligations.
No new source was needed/fetched: discovery/historical custody remains the parent
handoff dated2026-10-11. No crypto, HTTP/service, credentials, dependencies, tests,
provider/callback/runtime or compiler was executed by this worker. Lead module
and four authored authentication-contract fixture bodies were independently read,
with no required correction; all-asserted shape/correlation still leaves the real
LoginGate blocked. Source fixtures are not authentication/replay/crypto evidence;
compile validation remains lead-owned. M16 is separately published.

## M18 scheduler and connected queue review addendum

[M18_REVIEW.md](M18_REVIEW.md) records independent read-only scheduler/queue,
module/contracts, internal-frame enqueue helper and nine scheduler plus five
connected queue fixture bodies (fourteen total).
No production blocker or pending required fixture correction remains. An owner
corrected stage-state documentation to distinguish attempted Pending failures
from preflight AlreadyStaged preserving staging. Global checked process-local
tokens reject stale/foreign jobs; issuance never wraps and mutable session access
invalidates all jobs before lifecycle changes. Inline constructor/finish errors
retain consumed/blocked ownership; caller Drop/process loss remains outside it.

Stage charges256 sample and configured maximum-draw credits before each full
synchronous generation attempt, without failure refunds. Success actual-work
counts differ from conservative charges. Commit fallibly copies bounded staging,
rechecks snapshot/session/host absence and retains original staging on error;
cancel cannot undo a committed dirty resident. Logical staging/copy/host limits
and allocator/atomic contention/CPU costs remain separate from generation credit.
Whole-step queue rejection retains FIFO; accepted per-command failures consume
intent without batch rollback. Cancellation and later queued mutation are separate.
Latest source assertions cover competing staged commits preserving a failed stage
and prior dirty resident, conservative 512-draw charges versus 256 actual draws,
staged-only unavailable terrain, and incomplete/malformed/full-queue frame input
preserving pending intent. Consumed-byte acknowledgement follows successful
queue push only; the literal 22-byte envelope is original internal wire.

No compiler, tests/filesystem fixtures, runtime/provider/HTTP/callback, installation
or new research was performed by this worker. Authentication stays fail-closed and
terrain remains original. DEVELOPMENT_BLOCKERS evidence needs were reread and
require no generic user approval for current pure work; exact auth/config/play/
lawful-data/worldgen and authorized runtime observation gates remain unchanged.

## M19 actor ownership review addendum

[M19_REVIEW.md](M19_REVIEW.md) records read-only actor production/contract,
movement/inventory primitive and six lead fixture-body review without a required
correction. Private process-local checked owner IDs and admission generations
reject foreign/stale/reused handles; rejected admission returns complete incoming
inventory inline. Retirement returns state once. Exact expected revision and next
revision overflow checks precede callbacks or inventory mutation; returned errors
preserve state, while successful blocked motion deliberately advances revision.
Generated terrain integration leaves session step and dirty checkpoint token
unchanged. Exhaustion/allocation/MAX revision branches are source-reviewed only.

No compiler, runtime, tests/filesystem scenarios, callback/provider execution,
external research or imports were performed by this reviewer. Logical actor and
inventory caps are not physical memory or callback work quotas. Explicit caller
retirement handles custody; Drop/process loss remains outside preservation.
Authentication, permissions, actor persistence and exact-release parity remain
unsupported. M20 intent review is separate and is not included in this milestone.

## M20 connected actor intent review addendum

[M20_REVIEW.md](M20_REVIEW.md) records independent read-only intent production,
contract and nine fixture bodies reviewed initially in the staging path before
lead promotion after separate M19 publication. No required correction was found.
The exported original actor-frame enqueue helper and two connected lead bodies
were also reviewed without correction: eleven M20 bodies total. Consumed-byte
acknowledgement follows successful queue admission only; incomplete/malformed/
full-queue rejection preserves intent. Coalesced input acknowledges one frame.
The fifteen-byte literal original ID2 frame supplies no actor or revision bytes.
Fixed thirteen-byte parsing supplies operation fields only; the trusted caller
chooses actor handle/revision, Actors owner, session and solid-state policy. No
identity, authorization, world binding or release packet semantics follow.

Complete batch/step/query-sum/credit/result-allocation preflight preserves queue,
actor contents and credits on rejection. Accepted dispatch charges one operation
per intent and the full query cap per move without refunds for stale/blocked/error
outcomes. Serial individual failures consume intent and preserve earlier success.
Queue-local step/results are not replay proof; cancellation drops pending intent
only. Fixtures cover literal/truncation boundaries, conservative credits, capacity
and overflow, revision/foreign/reused handles, generated collision/inventory,
unavailable motion and query/distance errors. Step MAX/allocation failure remain
source-only branches, not forced runtime observations.

No compiler, tests/filesystem scenarios, callbacks/providers/runtime/HTTP or new
research were executed by this reviewer. Logical caps do not promise physical
memory, CPU fairness, authentication or Minecraft parity. Existing finite release
and lawful-data evidence gates remain unchanged.

## M21 coordinated actor/world persistence review addendum

[M21_REVIEW.md](M21_REVIEW.md) records independent read-only actor codec/HostStore,
actor dirty/generation/token/restore, coordinated checkpoint and source contract
review plus fourteen fixture bodies (four storage, six owner, four coordinated).
No pending required correction remains. Actor encoded-count widths were confirmed
in the first preparation pass before copies; checkpoint type import visibility was
resolved by public reexports. Coordinator preflight is explicitly logical owner/
revision/resident-set validation, not a guarantee that later record caps, encoders,
allocations or I/O cannot fail.

Same-lock fixed paths and bounded actor records retain corrupt target/temp bytes
without repair; failed chunk/actor write/rename leaves owned temps for inspection.
Fresh restore preserves actor data/revisions while replacing process-local handles
and granting no bindings. Generation visibility and directory acknowledgement stay
separate. Ordered independent commits stop on first returned error, retain prior
receipts and mark later records NotAttempted; committed-owner rejection exposes
its visible receipt and rename errors can be visibility-ambiguous. No cross-record
transaction, rollback, deletion, blind retry or crash-consistency claim follows.

No compiler, runtime, filesystem scenarios/tests, callback/provider/HTTP, external
research or imported game data/implementation was executed by this reviewer.
Fixture assertions, forced fault/exhaustion branches and physical durability are
distinct evidence. Existing finite authentication, permissions, lawful release data
and exact-release save/gameplay/runtime gates remain unchanged.

## M22 host binding and revocation review addendum

[M22_REVIEW.md](M22_REVIEW.md) records read-only bindings, bound-intent queue,
connected adapter, exports/contracts and fourteen prospective source bodies
(four registry, eight queue, two frame) without a required correction. Checked
global registry owner/private slot generations reject foreign/revoked/reused
tokens. Live actor validation prevents retired/restored owners from retargeting
grants; stale associations remain until explicit host revocation/disconnect.
Opaque keys and per-registry uniqueness establish no global authenticated identity.

Queued intent retains only binding token, expected revision and operation fields;
dispatch resolves the current registry and actor before every actor effect.
Whole-batch preflight preserves pending state on rejection. Accepted invalid/
revoked/stale outcomes spend conservative credits and are consumed, while earlier
success persists. Immutable registry borrowing makes this synchronous validation
after host revocation, not concurrent interruption. Cancellation drops pending
intent only. Frame tokens/revisions are host arguments; operation bytes and queue
consumption acknowledgement never grant permission or promise actor success.

No compiler, tests/filesystem scenarios, callback/provider/HTTP/runtime, new
research or imported game data/implementation was executed by this reviewer.
Counter/MAX/allocation faults remain source-only, not fixture-forced evidence.
Logical bounds supply no physical heap/CPU/fairness claim. Login remains blocked;
actual authenticated host binding, release lifecycle and lawful-data/runtime
acceptance gates remain unchanged. M20 direct dispatch stays trusted internal-only.

## M23 status executable source review addendum

[M23_REVIEW.md](M23_REVIEW.md) records config/main/transport/runtime and connected
candidate/stream/driver/manager source review. Authored eight prospective fixture
bodies: three pure launch, two synthetic I/O mapping and three scripted manager
status paths. World/lead independently reviewed without required correction.
Literal existing protocol777 handshake, signed-min ping, partial writes, explicit
experimental zero-player JSON, unsupported login/transfer, cap8 rejected transport
custody and queued-output cancellation are source assertions only.

Private opt-in config rejects before socket APIs; default/help never bind. Fixed
logical manager/work bounds, nonblocking one-call mapping, absolute age, bounded
admission grace/cancel/retire and counter saturation match reviewed contracts.
Grace still permits full driver reads/writes on existing connections; no concurrent
deadline, peer receipt, physical memory or graceful Ctrl+C proof follows. Runtime
getter/import mismatch was corrected before final review; no pending correction.

No executable/socket, callbacks/providers, tests/filesystem fixtures, compiler,
network/service request, installation, research or deployment was performed by
this worker. Lead compile-only evidence is separate. Existing narrow derived
candidate provenance, owner runtime acceptance and authentication/gameplay/release
evidence gates remain unchanged. This milestone includes no further storage design.

## M25 pure journal/planner source review addendum

[M25_REVIEW.md](M25_REVIEW.md) records final independent review of the bounded
borrowed journal/mark codec, pure observation planner and coordinated receipt
bridge. Authored five journal fixture bodies and reviewed six planner plus two
receipt bodies (thirteen total). World independently reviewed the five journal
bodies without required correction. No remaining source finding was identified.

Complete structural scan and nested validation, checked generation succession,
exact envelope/plan equality, independent byte/count caps and actual descriptor
reservation match the reviewed contract. Allocation errors remain resource errors.
Caller acknowledgement/capability and receipt durability labels are not proof.
Every planner decision still blocks loading and retains evidence/dirty owners;
filesystem-adapter-unimplemented and adapter-needed remain unconditional. The
receipt bridge preserves failed-visible commits and NotAttempted separately,
adding directory uncertainty without inventing durable plan/mark acknowledgement.

This worker executed no compiler, fixture/helper, runtime, filesystem scenario,
socket/status executable, callback/provider, authentication or network operation.
No external source or data was retrieved/imported. Parent compile-only evidence
is separate. Filesystem publication, raw host recheck, durable namespace issuance,
recovery execution and crash/runtime acceptance remain unimplemented gates; no
automatic repair/delete/replay or cross-record atomicity is claimed.

## M26 bounded observation review addendum

[M26_REVIEW.md](M26_REVIEW.md) records independent final review of the frozen
host observation source/contract and five prospective fixture bodies authored in
storage/tests/observation.rs. World independently reviewed the five without
required correction. Source bounds/private session custody, complete-byte equality,
retained failure prefixes and explicit Unsupported durability match the contract.

Fixtures cover independent preflight rejection with unchanged credits, conservative
no-refund capture charges, absence/change/exact equality, foreign and incomplete
baseline rejection, read-call exhaustion, metadata oversize/nonregular targets,
and selected plan/mark names retaining malformed raw bytes. Source fixtures remain
unexecuted. Neither metadata checks nor recheck excludes hostile external races,
proves stable future bytes or supplies recovery/durability permission. Logical
work caps bound authored calls/bytes rather than OS latency or total physical heap.

Reviewed parent M26_NEXT_GAMEPLAY as a future bounded neighbor/CAS design only.
No status-host source, shared production or external reference/data was changed.
This worker performed no compiler, filesystem scenario, fixture/helper, callback,
provider, socket, runtime, network or authentication operation. Parent compile-only
evidence is separate. Journal publication, durable issuance, exact-before commit,
directory acknowledgement and recovery/crash acceptance remain separate gates.

M26 final shared-document review: README/architecture/completeness/blockers/
provenance/team ownership additions retain the reviewed source-only boundaries.
The next gameplay proposal is simulation-authored (correcting earlier parent-owned
attribution). Lexical-scope fixture borrow release retains the scenario; review
flagged its expected changed bytes also needing to be returned from that scope.
No production behavior finding, execution or compilation by this worker.
Final formatted `(appeared, changed)` scope return was reread and resolves the fixture finding; all assertions and borrow release are preserved. M26 review evidence is frozen with no remaining correction.

## M27 resident interactions review addendum

[M27_REVIEW.md](M27_REVIEW.md) records independent final read-only review of the
resident interaction owner, producer contracts and eight prospective fixture
bodies. No required correction remains. Pure conservative 7n fanout/coordinate
preflight and fallible staging precede a single ordered world step; only its actual
changed outcomes publish reserved FIFO notices, with duplicates preserved. Drain
charges whole-prefix notice/query/proposal allowances before resident-only reads
and returns CAS proposals for explicit later application, without world mutation.
Supported/below-MIN fixture additions were independently checked against query
counts. Pending finish and explicit cancellation preserve dirty session custody.

[M28_BOUND_BLOCK_REQUIREMENTS.md](M28_BOUND_BLOCK_REQUIREMENTS.md) is a separate
lead-approved design proposal, not an implementation: immutable live actor/binding
checks, all-selected preflight, preallocated filtered commands/index mapping and
one M27 step prevent per-intent whole-error ambiguity. Authentication remains
blocked. Caller opaque states and support policy imply no vanilla rules/parity.

No compiler, fixture/helper, filesystem scenario, callback, socket, runtime,
network, authentication or external research/import was performed by this reviewer.
Parent compile-only evidence is separate. Logical credits/reservations establish
no physical heap quota, cumulative CPU deadline, termination or runtime acceptance.

## M28 bound block intent review addendum

[M28_REVIEW.md](M28_REVIEW.md) records original host-bound block queue production
and eight independently authored prospective fixtures initially staged outside
Git/Cargo until separate M27 publication. World and simulation independently read
all eight without required correction. Lead owns promotion/export, shared contract
and compile-only publication checks. The requirements document is now historical
reviewed design; M28_BOUND_BLOCKS describes the selected implementation/API.

Whole count/step/work/allocation and conservative all-pending fanout/coordinate
preflight precede immutable live actor/binding checks and exactly one filtered
M27 advance. Original indices and serial CAS effects are preserved through mixed
revoked/live admission. Whole failure retains queue/credits/world; accepted errors
consume requests without notices. Empty/all-invalid advances queue step only.
Checked i64 reach subtraction, actor residency/revision and no mutable actor/grant
escape preserve the deliberately original policy. Caller owner/world association,
identity and permission establishment remain external; no authentication enabled.

Source fixture scenarios include revoked/regrant/foreign/retired/stale identity,
serial changes/conflict, rejected budget/fanout/boundary/session cap, signed reach,
revoked support proposal, capacity/empty/cancellation and mixed index mapping.
No scenario/helper/test, compiler, filesystem work, callback, socket/runtime,
network, authentication or external research/import was executed by this reviewer.
Logical credits account accepted work, not every readonly query attempted before
whole rejection, CPU deadlines or strict physical memory. Prior recovery/parity
and dirty-owner caveats remain; parent compile evidence is separate.
M28 final promotion/contract read: actual formatted production and eight fixtures
were promoted after verified M27 publication. Contract wording was corrected to
nested editor-local BlockEvent index zero versus outer original request index;
review reread the correction with no remaining finding. Parent reported compile/
no-run-link/clippy checks for 340 authored bodies (339 Windows, one Unix-only),
separate from this worker's source-only review and no execution. Evidence frozen.

## M29 lead-recorded milestone evidence

Protocol team authored eight original pure geometry fixture bodies and independently reviewed source/contracts; world/simulation/lead reviews found no required correction. Lead corrected no production behavior; a caller-copy assertion resolved the fixture lint. Compile/link/lint passed; none ran. M30 connected placement fixtures remain outside Cargo/Git until this milestone is published.

## M30 lead-recorded milestone evidence

Protocol team authored eight connected original placement bodies and independently read final source/contracts. World/simulation/lead reviews found no required correction. Current-grant replay, exact reselection, captured expected-target conflicts and rejected proposal custody are source contracts. Compile/link/lint passed; no fixtures or filesystem helpers ran.

## M31 lead-recorded milestone evidence

Protocol team authored eight connected item/world bodies and frozen requirements/review; simulation caught and protocol fixed missing InventoryError import before compilation. Independent four-team guard/wrapper/fixture review found no remaining correction. Twelve new source bodies compile/link/lint only, none executed. M32 draft remains separate until M31 publication.
