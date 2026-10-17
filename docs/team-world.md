# World team delivery

This milestone supplies original in-memory sparse storage for one dimension
context. `ChunkStore` implements shared contract v0.1 (`BlockWorld`), with explicit
load/unload, a configured default internal state, maximum loaded chunk count and
maximum non-default entries per chunk. Empty loaded chunks consume chunk capacity.
Reads and writes to unloaded chunks return `Unavailable`. Policy capacity failures
return `Capacity` before mutation. Updating or removing an existing entry works
when a chunk is full, and setting the default state removes its sparse entry.

The x/z partition uses Euclidean division by 16 and a remainder from 0 through 15.
Thus world x=-1 belongs to chunk x=-1 at local x=15, and x=-16 belongs to chunk
x=-1 at local x=0. Signed y coordinates are preserved, including both i32 extremes.
The width 16 is an **original policy awaiting release evidence**, as specified in
[TEAM_CONTRACTS.md](TEAM_CONTRACTS.md); this team consulted no public chunk-format
specification. It claims no Minecraft storage-format or release compatibility.
Ordered owned chunk snapshots capture default state plus explicit local entries;
they perform no disk I/O and represent neither serialization nor a revision log.

## Bounds and limits

Zero capacities are valid. The caller selects finite usize limits; the store
contains at most max_chunks * max_entries_per_chunk entries mathematically, but
it never computes or allocates that product. Each operation allocates only on
demand. A snapshot copies at most one chunk's entry bound. Allocator exhaustion
uses the standard Rust allocator behavior and is not reported as WorldError.
No automatic loading, disk persistence, world generation, dimension identity,
vanilla block registry IDs, assumed vertical limits, lighting or parity exists.
Unloading deliberately discards data; reloading starts with the configured default.

## Evidence and review

Eight authored test cases cover negative/extreme coordinates, explicit unloaded
state, returned previous state, independent capacity limits, failure atomicity,
replacement/removal at capacity, zero capacities, unload/reload and owned snapshots.
Test source is intended for compile-only validation and must never be executed
under this branch's instructions. Compile evidence is recorded by integration.
Manual review confirmed each capacity check precedes mutation and no read path
loads a chunk. All horizontal conversions derive from Euclidean remainders within
0..16, so the u8 conversions cannot truncate. BTreeMap iteration makes snapshot
entry ordering deterministic. There is no unsafe code, dependency or runtime hook.

## Provenance

Read sources: this branch's AGENTS.md, TEAM_CONTRACTS.md, PROVENANCE.md and the
shared ironleaf-model contract. No Pumpkin/Minecraft implementation, decompiled
code, extracted data, assets or JARs were read or copied in this team's work.
The broader project has prior Pumpkin reference exposure, as acknowledged in
[PROVENANCE.md](PROVENANCE.md); this delivery makes no legal clean-room claim.
New Rust and documentation are originally authored for Ironleaf and follow the
project's GPL-3.0-only policy. No external specification attribution is newly
required because the partition width is explicitly original policy.

## M1 atomic snapshot restoration

`restore_chunk(&ChunkSnapshot) -> Result<(), SnapshotError>` validates and restores
one original memory snapshot. It accepts unordered input and exports deterministic
key order afterward. It rejects entries beyond the configured per-chunk count,
local x/z coordinates outside 0..16, duplicate local positions, mismatched default
state identities, and entries redundantly storing the default state. These are
original policies, not NBT, region-file or game compatibility requirements.

Count and new-resident chunk capacity are checked before staging allocation.
Replacing a resident chunk is allowed when the loaded-chunk limit is full. The
replacement BTreeMap is staged separately; only a fully validated map is committed,
so every returned error preserves every existing chunk and cannot partially load
a new chunk. Empty snapshots load or clear a chunk and still consume chunk capacity.
`SnapshotError::World(WorldError::Capacity)` reports either logical capacity limit;
the other variants report the rejected position or default-state identities.

Restoration temporarily retains the old chunk and at most one additional bounded
chunk map. Standard allocator exhaustion remains outside returned error handling.
Caller-owned input can exceed the bound, but is rejected by length before entries
are traversed or copied. No serialization, file access, revision log or release
data was added. Public snapshot fields remain caller constructible; restoration
does not trust them. M1 introduces no dependency or shared model changes.

Five additional authored test bodies cover manually constructed hostile snapshots,
late-entry failures preserving resident/other chunks, replacement at full capacity,
ordered output, full opaque u32 state values, zero limits, empty restore, partial
new-chunk rejection and export/restore round trips. They must only be compiled;
none were executed by this team. Integration records compile evidence. Source
review confirms the live-map insertion occurs only after the validation loop.

## M2 original internal snapshot codec

Public `snapshot` module exposes the frozen `SnapshotLimits`, `encode_snapshot`
and `decode_snapshot` API, with explicit `CodecError` results. The newly authored
[INTERNAL_SNAPSHOT.md](INTERNAL_SNAPSHOT.md) documents the 24-byte ILCS v1 header,
10-byte entries, exact length and canonical ordering policy. This is an internal
memory serialization format with no vanilla persistence or release parity claim.
Both paths bound count and checked byte size before allocation and use fallible
Vec reservation. Encoder rejects noncanonical input instead of sorting; decoder
checks header and exact size before allocation and rejects malformed entries.
No store access or mutation exists in the codec. Restoration remains separately
validated against the destination store's capacities and default-state identity.

M2 test source covers round trips, complete numeric domains, signed y ordering,
header bytes, corruption, all truncation prefixes, trailing data, hostile counts,
byte/entry limits and noncanonical entries. Tests were authored only; this team
performed neither compile nor execution, leaving compilation to integration.
No dependency, shared model change, install, external implementation or extracted
data was introduced. The owner's frozen format contract is the only new source.

## M3 borrowed NBT structural parser

Authored `ironleaf-nbt/src/lib.rs` exposes the frozen root modes, limits, borrowed
root result and prefix/exact/transactional Reader APIs. [NBT_CONTRACT.md](NBT_CONTRACT.md)
records historical evidence, intentional strict policies and exact accounting.
Parser uses no heap allocations or AST; bounded recursive traversal consumes
known tag structures while preserving all opaque string/name and numeric bytes.
Reader cloning makes every failure atomic with respect to caller cursor state.
Configured depth must be 1–64; all remaining input counts toward the byte cap.
Root/list-element/compound-child tags count; compound End does not. Per-collection
bounds cover immediate compound children as well as array/list counts. Negative
counts, unknown types, invalid roots and excessive budgets are explicit errors.

Historical wiki.vg NBT specification prose/table (#mcdevs, archived by c4k3) was
consulted, not external implementation code. Its nonpositive-list acceptance is
deliberately narrowed; unnamed root mode is explicit caller policy. The parser
makes no modified UTF-8, Java 26.3 schema, decompression or persistence claim.
Lead owns fixture tests, Cargo, integration and compile evidence; this team made
no shared changes and performed no compile, runtime or installation.

## M4 typed borrowed NBT views

Authored `ironleaf-nbt/src/views.rs`, its public module declaration, eight test
bodies in `tests/views.rs`, and [NBT_VIEWS.md](NBT_VIEWS.md). Root view APIs perform
complete structural validation before private container construction and preserve
Reader rollback. All 12 payload types have typed borrowed access, with floating
point bit patterns retained exactly and integer arrays decoded on demand through
checked bounds. Lazy list/compound iterators reuse the existing structural payload
traversal and retain absolute depth/original limits. No caller-forgeable ParsedRoot
conversion is exposed. Exact-byte name iteration and lookup preserve duplicates:
first-match lookup is explicit, unique lookup scans all and rejects ambiguity.

Production view code allocates no heap and copies no payload; arrays/containers
have private fields. All iterators report Result items and fuse after error/end.
Text decoding is separate work owned by simulation; no text source was edited.
No new source imports, artifacts, dependencies or release claims were introduced.
This team did not compile or execute tests; lead owns compilation and integration.

M4 read-only review of simulation-owned text and lead-owned view-frame integration
found no required correction. Canonical and documented compatible text modes were
checked against [Java 25 DataInput format/readUTF prose](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#readUTF()).
No implementation was copied or imported. Text validation constructs private
views before iteration; prefixed field validation commits Reader clones only on
success. Integration isolates one bounded frame then calls full typed root
validation. Raw-name lookup remains separate from decoded-unit equality. The
simulation reviewer independently found no required correction in views source,
eight tests or NBT_VIEWS.md. These are source-review findings, not runtime parity
or executed test evidence.

## M5 original chunk NBT record

Authored `ironleaf-storage/src/lib.rs`, eleven source-only tests in
`ironleaf-storage/tests/record.rs`, and [CHUNK_RECORD.md](CHUNK_RECORD.md). This
small paired writer/reader uses the owner's custom schema, separate from vanilla
chunk persistence and from the earlier ILCS snapshot byte format. Fixed layout
sizes were independently recomputed as 86/101 base bytes plus 45 per entry.
Writer validates all entries, checked sizes and output capacity before touching
the caller buffer; its fixed scalar/ASCII commit allocates no heap. Reader uses
fully validated borrowed typed views, strict unique raw field matching and an
independent entry cap before fallible staged snapshot allocation.

No world mutation, file I/O, compression, generic owned NBT AST, external code,
game artifact or compatibility claim was added. The simulation team's initial
independent read-only source review found no required correction and confirmed
the size formulas, derived structural budgets and allocation preflight. Protocol
review is separately coordinated. This team performed no compile or execution;
lead owns shared Cargo, integration and compile evidence.

M5 read-only text-writer review found unit/byte sizing, canonical groups, prefix
representation and output capacity checked before mutation, with original UTF-16
units and unused output tail preserved. Integration review found strict complete
record decoding before separate atomic world restoration; the boundary accepts
no simulation/queue handles. Protocol production review found no blocking source
issue; its duplicate-field fixture offset observation had already been corrected
to index 42 during this team's manual fixture review. No reviewed foreign-owned
file was changed and no runtime parity is implied by these source reviews.

## M6 trusted-root host persistence

Authored `ironleaf-storage/src/host.rs`, seven source-only test bodies in
`tests/host.rs`, and [HOST_PERSISTENCE.md](HOST_PERSISTENCE.md). Existing trusted
stable roots use exclusive cooperating-writer markers, generated signed-coordinate
paths, bounded 13-byte ILCF v1 generation envelopes and exact NamedFile original
chunk records. Reads validate metadata and complete bounded content, including
filename coordinate identity; corruption never triggers repair. Commits reread
exact expected generations, preencode, create exclusive same-root temporaries,
write/flush/file-sync/close and rename. Pre-rename errors preserve targets and owned
temporary cleanup is best-effort. Rename errors can have unknown outcomes on
unsupported filesystems and require caller inspection/reconciliation. Acknowledged
rename always yields a commit report; directory uncertainty is separate status.

No physical durability/crash-atomicity, hostile-path race defense, network-filesystem,
game layout or runtime qualification claim was introduced. Public Rust std API
documentation was consulted without importing implementations. Conditional fixture
source covers Unix symlinks; no rename-failure injection or crash qualification
was performed. Lead and protocol read-only source review found no algorithm blocker
within the trusted stable local-root scope and required the explicit rename-error
uncertainty caveat above. No tests, filesystem fixtures, runtime programs or installs
were run by this team. Lead owns module wiring, shared interfaces, integration and
compile-only evidence; it reported format/check/test-no-run/clippy completion.

## M7 explicit host lifecycle

Authored `ironleaf-integration/src/lifecycle.rs` and
[HOST_LIFECYCLE.md](HOST_LIFECYCLE.md). Lifecycle privately owns one HostStore and
at most one editor; readonly resident access introduces no mutable escape. Load
and explicit empty creation reject resident presence before host I/O. Missing and
corrupt targets never trigger implicit creation. Edits/checkpoints preserve existing
editor/coordinator error boundaries. Dirty unload requires explicit DiscardDirty;
normal unload rejects it unchanged. Dirty finish returns the entire lifecycle in
a must-use blocked result, while clean finish transfers the still-lock-owning store
without I/O. Must-use/drop/termination limitations and independent editor/record
bounds are explicit. No automatic saving, reload, hidden cleanup or replacement
was added. Simulation owns independent source-only tests and lead owns module wiring
and compilation. This team performed no compile, runtime or filesystem test execution.

Final read-only review of simulation's six lifecycle fixture bodies found no
required correction. Final load errors wrap host failures as Host and editor
construction failures as Edit. Lead's finish-only result_large_err lint allowance
is consistent with returning the entire dirty owner inline without allocating
during blocked shutdown; HOST_LIFECYCLE.md records the reason and drop limitations.

## M8 bounded operator parser

Authored ironleaf-host/src/parser.rs and OPERATOR_COMMANDS.md. Exact original
ASCII grammar uses only space/tab tokens, LF lines and optional terminal CR;
controls, non-ASCII, unsupported keywords/arity and integer syntax/range errors
are rejected. Complete first-pass validation/counting precedes actual-count
fallible vector reservation and second-pass emission. Fixed token storage avoids
per-line allocations. Input, raw-line and command bounds remain independent;
blank lines consume byte/line budgets. Parsing performs no host mutations or I/O.
Lead owns shared interfaces, parser test source and compilation; simulation owns
the runner/fixtures. No compile, tests, runtime, filesystem fixtures, installations,
imports or deployments were performed by this team.

Protocol read-only review found no required parser correction. World-team review
of simulation's runner.rs and four independent runner fixture bodies found no
required correction: count/outcome reservation precede actions, full input parsing
precedes lifecycle access, serial results retain indexes and continue after errors,
Edit failures remain events, checkpoint tokens are fresh, and caller ownership
persists. Fixture source covers rejected suffixes/counts without prefix mutation,
ordered status/errors, explicit durability-dependent unload/reload, conflict and
capacity events. These reviews establish source consistency only, not execution.

## M9 bounded world session and world-generation input map

Authored integration/src/session.rs, WORLD_SESSION.md and WORLDGEN_REQUIREMENTS.md.
Session privately owns at most two sorted residents with cached per-chunk and
aggregate counts, explicit host residency, ordered step results, independent sorted
checkpoints and dirty-blocked finish returning the full owner. Growth checks occur
before editing; removals free aggregate capacity and only changed Applied events
update counts. No implicit loading/generation/save/eviction or whole-world commit
was introduced. Java SE 25 primary numeric/Random specification pages were read
for requirements prose; no implementation/data imported. ACM noise DOI retrieval
failed, explicitly recorded without relying on unverified content. Authoritative
release-specific pipeline/data/rights remain unresolved; original numeric policies
are distinct from Java and game compatibility. No compilation, tests, filesystem
fixtures, runtime, installations, game/archive access or denied-source access by
this team. Lead owns shared interfaces/compile; simulation independent fixtures.

Read-only review of seven independent session fixture bodies found no required
correction: signed routing, count accounting and deletion reuse, perchunk failure
events, step preflight/empty step, pre-I/O guards, dirty finish recovery, sorted
independent partial checkpoint publication and zero/hard bounds match source.
Source-only evidence does not establish runtime behavior.

## M10 connected point-cell movement fixture source

Authored four independent integration/tests/movement.rs fixture bodies against the
readonly WorldSession adapter. They cover clear movement across negative/zero
chunk boundaries, a right-resident obstacle stopping X while Y/Z continue, unloaded
reads after staged progress preserving the original actor without implicit loading,
and query-budget/start-block/zero-motion behavior. Prepared snapshots, revisions,
dirty/generation state, resident counts, aggregate entries and world steps remain
unchanged by motion; no actor persistence or host publication is introduced. Fixture
root creation attempts are bounded to 32 and cleanup targets only the newly created
owned root. These filesystem fixture bodies were authored only, never executed.

Read-only review of simulation movement.rs, eight pure fixture bodies and the lead
session adapter found no required correction: unsigned magnitude/checked distance
and endpoint preflight precede callbacks, query budgets count the initial cell,
X/Y/Z unit staging commits actor only on success, blockage stops only its axis,
and callback side effects are explicitly outside rollback. This is an original
integer-cell point policy, not AABB/player physics or a gameplay parity claim.
No compilation, tests, runtime, filesystem fixture operations, installs, game/code
imports or denied-source access were performed by this team. Lead owns validation.

## M11 narrow candidate transport source review

Authored M11_SOURCE_REVIEW.md review criteria and baseline observations of Java
experimental profile/session/status and wire primitives/framing. Checked JSON
two-pass bounds/fallible reserve, response-before-phase commit, exact payloads,
strict-policy/evidence distinctions and dependency isolation from host/world.
Candidate constants/string/framing details await lead facts and source freeze.
Supplied bytecode-derived facts were received from parent only; this team inspected
no game bytecode/archive, implementation or extracted data. No compile, tests,
runtime, sockets, filesystem fixtures, installation or deployment performed.

Frozen candidate source reviewed with no required correction: positive bounded
caps and supplied reference maxima, private distinct transfer selector with preserved
phase on unsupported transfer/login, complete response allocation before phase
commit and fail-closed broad resolver. String/frame facts received from parent
were appended without claiming secondary-prose corroboration or direct bytecode
review. Strict matching/echo/order/UTF8 policies remain distinct from shape facts;
no storage/world operation is reachable through Java/wire-only dependencies.

Reviewed eight independent candidate fixture bodies with no required correction.
Literal vectors, directional IDs, signed BE echo policy, exact/error phase behavior,
strict selector/order policy, UTF8 byte/UTF16 boundaries and escaped JSON/frame
preflight assertions match source. Fixture vectors are authored from supplied facts,
not captured traffic or interoperability execution. M11 review docs frozen.

## M12 bounded socket-free candidate stream

Authored java/src/stream.rs and M12_STREAM.md. Full bounded receive/output queue
reservations precede pushes; input is all-or-none, complete-frame process budgets
precede state changes and cloned candidate staging commits only after actual retained
output credit succeeds. Partial output acknowledgement refunds retained bytes only
when the full front frame pops. Normal EOF/pong retain output for drain; fatal
frame/session/truncation/capacity closes clear pending buffers; transport abort is
explicit. Earlier accepted frames and externally acknowledged bytes are not rolled
back. Counters, compaction, bounded encoding/retry limits and original stream policy
versus M11 factual scope are documented. Lead owns Clone/module/validation, simulation
independent fixture source and protocol review. No tests/compiler/runtime/socket/file
operations, installations, implementation/game data imports or deployment by this team.

Lead/simulation read-only production reviews found no required correction. Reviewed
ten independent stream fixture bodies with no required correction: fragmentation,
coalesced exchange, exact budgets, retained credit/front acknowledgement, EOF/fatal
distinctions, header versus payload error deferral and transport abort match source.
No fixture execution; source/compile consistency is not transport runtime evidence.

## M13 bounded socket-free callback driver

Authored java/src/driver.rs and M13_DRIVER.md. Private stream plus initialized bounded
scratch adapts trusted read/write callbacks without sockets/I/O dependencies. Shared
per-call process/read/write credits, counted attempts before callbacks, clamped spans,
valid-write-only acknowledgement, write priority and one Pending per direction per
call preserve stream ownership. Reads require NeedInput; output may drain with zero
process credit. Faults abort buffers with explicit per-call tags; prior acknowledged
effects cannot roll back. Original stop precedence, EOF/drain and callback responsibility
are documented. Protocol independent source review found no blocker. Lead owns wiring/
compile, simulation scripted fixture source. No compiler/tests/callback/runtime/socket/
filesystem operations, installs, implementation/data imports or deployment by this team.

Lead/protocol/simulation read-only production review found no required correction.
Reviewed ten independent scripted driver fixture bodies without required correction;
fragmentation, partialfront acknowledgement, sharedcredits, Pending directionality,
backpressure, EOF/fault boundaries and closednocallback assertions match source.
Callbacks and test scripts were never executed by this team. M13 files frozen.

## M14 bounded connection manager

Authored java/src/connections.rs and M14_CONNECTIONS.md. Fixed slots privately own
transport/driver pairs with validated stable generation handles. Rejected admission
returns the transport; closed/unretired owners remain charged; only explicit closed
retirement returns transport, checked generation exhaustion prevents handle reuse.
Independent checked input/output/scratch/frame-slot totals and one simultaneous
candidate transient allowance precede allocation. Caller bounded event storage and
subtractive shared/local budgets support one visit per slot; partial cycles resume
and full cycles rotate the next first owner. Checked discard preflight, original
cancel/drain semantics and untouched event tail are explicit. Lead owns cancellation/
wiring/compile; simulation fixtures; protocol review. No compiler/tests/callback/runtime/
socket/filesystem operations, installs, implementation/data imports or deployment.

Lead/protocol/simulation read-only production review found no required correction
after full-cycle rotation. Reviewed ten independent manager fixtures with no behavioral
finding; lead identified an expect_err lint issue for simulation to remove, and
simulation reports explicit Result matching now replaces it. Exact aggregate/transient
caps, returned admission ownership, stale generations, sparse/full
cursor behavior, local/global usage, retirement/cancel and bounded event tails agree.
The MAX-generation exhaustion branch was reviewed but not reached by public fixtures.
No callbacks/tests/compiler execution by this team. M14 source/docs frozen.

## M15 pure bounded login payload codecs

Authored java/src/login.rs and M15_LOGIN_CODECS.md against eleven parent-pinned
direction/role facts. Borrowed exact decoders allocate no heap; fixed16 ordered
property descriptors preserve raw semantics; mandatory session UUID and independent
UTF16/UTF8, array/rest/cookie/payload bounds are explicit. Pure payload encoders perform
complete successful count/preflight before fallible reservation and canonical fill,
excluding packet IDs/framing. JSON/identifier syntax, crypto/auth and Java malformed
acceptance gaps remain unresolved; no standalone512key cap invented. Packet/property
Debug redacts contents. Read-only lead gate/three fixtures review found no required
correction; it accepts only claimed Hello then blocks authentication with no play
path. Lead wiring/compile and simulation codec fixtures remain separate ownership.
No compiler/tests/runtime/callbacks/crypto/auth/socket/file operations, fetches,
installs, implementation/data imports or deployment by this team.

Reviewed eleven independent codec fixture bodies with no required correction; literal
roles/UUIDs, Boolean normalization, exact truncation/trailing behavior, independent
array/string/property/rest/payload caps and large Disconnect limits match source.
Simulation codec/gate read-only review found no correction. Adopted lead-approved
ClientboundLogin-only large_enum_variant allowance: bounded16inline property descriptors
avoid heap allocation; platform diagnostic832enumbytes is not a portable layout promise.
M15 source/docs frozen; no compilation or execution by this team.

Final independent boundary fixture covers profile/identifier/value32767 unit caps,
property64 and signature1024 (supplementary characters), plus each +1 rejection.

## M16 Java numeric subset and original generation

Authored world/src/java_numeric.rs, generation.rs and M16_GENERATION.md plus appended
WORLDGEN_REQUIREMENTS. Retrieved primary JavaSE25 Random/Math/JLS specifications,
including publicly displayed illustrative algorithms; independently authored numeric
rules with positive-cutoff rejection, signed-half long construction and explicit
floor/modulus overflow. No linkedimplementation/fixturedata imported. Original staged
256-column generation uses calleropaque states/y-range, a new wrapping coordinate mix,
shared draw/sample/entry budgets and exact-count fallible snapshot reservation with
canonical sorting. No Java/game seed graph, noise/biome/registry/height parity implied.
Lead owns modules/integration/compile, simulation source fixtures, protocol review.
No tests/compiler/helpers/gamearchive/runtime/install/deployment executed by this team.

Final M16 read-only review: ten independent numeric/generation fixtures and two
lead-owned generated-editor/motion fixtures found no required correction. Manual
origin LCG/high-bit arithmetic supports the original bound2/bound4 height vectors.
Lead and simulation production reviews also found no required correction. All owned
M16 source/docs frozen; test compilation remains lead-owned and no fixture/helper
was executed by this team.

Final narrow M16 review confirmed the added negative-low-word next_long edge in the
existing fixture: hand base65536 carries produce second-state limbs43887/20792/54489,
matching signed-low addition and the explicit2^32 unsigned-composition difference.
No required correction, production edit, helper calculation execution or new test
body; owned docs frozen again after this evidence append.

## M17 generated snapshot session admission

Authored readonly creation_entry_capacity, owned validated create_snapshot and
generate_session_chunk in the existing integration sources plus M17_SESSION_GENERATION.
Vacancy, checked aggregate accounting and editor snapshot/cap validation precede
the host existence read; only validated absence installs a dirty revision-zero
resident with no persisted generation. Generated entry capacity is clipped before
generation allocation; no checkpoint, replacement, implicit load or authentication
dependency added. Existing create_empty behavior preserved. Lead owns compilation,
simulation independent fixtures, protocol source review. No tests/compiler/helper/
filesystem fixture/runtime/gamecode/import/install executed by this team.

M17 final source review of all six independent connected generation/session fixtures
found no required correction. Protocol and simulation production/docs reviews found
none. Error precedence, retained tokens/accounting, conditional durability handling,
existing-record preservation and complete dirty finish custody match production.
Owned M17 sources/docs frozen; no tests/filesystem fixtures/compiler executed here.

## M18 bounded original generation scheduler

Authored integration/src/generation_jobs.rs and M18_GENERATION_JOBS.md. Scheduler
owns session custody, fixed reserved job slots and bounded retained staged entries;
global checked atomic private tokens reject stale/foreign use without terrain seed
effects. Stage precharges conservative full sample/draw credits before synchronous
generation and clips entry caps; commit fallible-copy preserves stage on failed
admission. Explicit cancellation precedes mutable lifecycle access, successful
commit invalidates job tokens without unloading residents, and failed constructor/
finish returns full owned custody inline. Logical work/memory bounds and their
transient/editor/host/atomic-contention exclusions documented. No compiler, tests,
filesystem fixtures, runtime, helper, threads, imports or installs executed here.

M18 final independent read-only review of eight scheduler fixture bodies found no
required correction; root/protocol production review also found none. Clarified
stage error docs to distinguish existing Staged preflight preservation from Pending
generation-attempt preservation. Reviewed lead SessionCommandQueue source with no
finding: whole-step rejection retains FIFO, successful step consumes all outcomes.
Owned M18 source/docs final frozen; no execution or compilation by this team.

## M19 bounded actor custody

Authored actors.rs and M19_ACTORS.md: bounded fixed slots own position/inventory,
global checked private owner handles plus nonwrapping slot generations, returned
incoming state on failed admission and exact-once retirement. Expected revision and
checkedincrement precede callbacks/mutation; existing staged motion and atomic
inventory transfer preserve state on returned errors. Successful blocked/unchanged
motion increments revision by original policy. Shared view exposes no mutation,
no identity/permission/persistence or vanilla gameplay claim. Lead owns independent
fixtures/module/compile; protocol review. No callback/test/compiler/runtime/helper/
filesystem fixture/gamecode/import/install executed by this team.

M19 final independent read-only review of six lead actor fixtures found no required
correction; protocol production/fixture review found none. Scoped move_actor-only
too_many_arguments allowance approved by lead preserves the explicit API. Numeric
overflow/exhaustion guards source-reviewed, not fixture-forced. Owned sources/docs
frozen for lead compile/publication; no test/callback/compiler execution here.

## M20 independent actor intent review

Read-only production review of actor_intents.rs found no blocker: exact original
payload contains no actor identity/handle/revision, trusted caller binding remains
separate, checked batch/step/query credits and fallible results precede all charges
or actor attempts. FIFO errors consume accepted intents without rolling back prior
successes; actor ownership revisions stay distinct from queue/world steps. Authored
M20_ACTOR_REVIEW.md within exclusive docs ownership; no production edits, callbacks,
tests, helpers, compiler, runtime, filesystem fixture or import execution.

Final M20 read-only review of all nine independent actor intent fixture bodies found
no required correction. Fixed signed/unsigned literal fields and malformed boundaries,
trusted binding, FIFO revision/individual failure consumption, whole-preflight
preservation, independent conservative work caps and generated collision/inventory
connection match source without identity/permission/gameplay claims. Review docs
frozen; no source changes, compilation, tests, callbacks or filesystem fixture runs.

Final M20 envelope followup: reviewed original ID2 helper and two lead frame fixtures
without correction. Full decode/payload validation precedes queue admission and only
successful admission acknowledges consumption; explicit host bindings are absent
from wire bytes. Eleven M20 fixture bodies reviewed in total, all source only.
Owned review docs frozen again; no runtime/compiler/callback/test execution.

## M21 bounded actor record persistence

Authored storage/actors.rs original ILAR body codec, host actor ILAF envelope read/
commit methods, and M21_ACTOR_RECORDS.md. Complete structural/count/byte validation
precedes codec allocations, exact actual reservation, sorted unique slots and strict
stack/presence policies. Shared fixed trusted-root writerlock and actors.ilaf/.tmp
paths, minhost/actorbytecaps, expectedgeneration, nonzero envelope, independent
rename/durability receipts. Refactored chunk/actor replace helper retains owned
temp data on write/sync/rename errors rather than automatic deletion; lock metadata
cleanup separate. Existing host fixture assertions reviewed for policy consistency.
No tests/compiler/callbacks/FSfixture/helper/runtime/import/install execution here.

M21 delivery additionally includes four authored actor_records fixture source bodies
and corrected historical HOST_PERSISTENCE temp-retention paragraphs under granted
ownership. Protocol four-storage source review no correction. Independently reviewed
six simulation actor checkpoint fixtures plus four lead coordinated receipt fixtures
and coordinator source without correction: fourteen M21 bodies total. Fresh owner
handles, prechecked revisions/tokens, uncertain durability and partial per-record
receipts remain explicit, never cross-record atomic. All owned M21 files frozen;
no tests, filesystem scenarios, compiler, helper or runtime execution by this team.

## M22 original host-issued actor bindings

Authored bindings.rs, four bindings.rs fixture bodies and M22_BINDINGS.md. Fixed
reserved slots/private globallyowned checked generation tokens, liveActorpreflight,
unique activeplayer/actor associations and explicit immediate revoke/disconnect.
Stale/foreign tokens and retired/restored actorhandles cannot retarget a grant;
lookup is registry-only and resolve checks liveActors. No persisted/authenticated
identity, gamepermissions, automatic actor deletion or network grant path. Sim owns
companion boundintentqueue/fixtures; lead module/compile, protocol review. No tests,
callbacks, compiler, runtime, filesystem fixtures, helpers or source/data imports.

M22 final read-only source review of eight companion queue fixtures plus root frame
helper/two fixtures found no correction; root/protocol registry/fourfixture reviews
also found none. Fourteen bodies total. Pending-token dispatch resolves current
grant and actorowner before mutation, so explicit revocation/reconnect/restoration
cannot retarget old intent; admission acknowledgment grants no authentication.
All owned binding sources/tests/docs frozen, no compiler/test/callback/runtime.

## M24 recovery contract design only, alongside M23

Authored M24_RECOVERY_CONTRACT.md as proposed/unimplemented original bounded plan/
mark custody, exact BEFORE/AFTER envelope identity rather than generation-only or
unreviewed hash assumptions, explicit partial/unknown/conflict classification and
operator-only quarantine/adoption. Actual M21 per-record receipts remain independent;
required raw-byte compare and stronger plan/mark sync APIs are not present. Windows
current directory-unconfirmed behavior cannot satisfy proposed durablemark policy.
Retention/work/scan/report quotas failclosed without pruning/replay/data deletion.
No Rust/API/fixtures, filescenarios/tests/compiler/runtime/socket/implementationread.

M24 design final freeze: direct final create_new publication replaces ambiguous
rename/no-clobber wording after root review; partial-final files remain InvalidEvidence
for inspection. Proposed checksum-free mark carries full exact bounded plan bytes,
with any compact digest substitution separately review-gated. No recovery implementation,
layout/API freeze, durability validation or execution claimed. M23 source/fixture
review evidence relayed to protocol separately; this append belongs to M24 publication.

## M25 pure bounded journal representation

Authored storage/src/journal.rs and M25_JOURNAL.md: borrowed exact BEFORE/AFTER
ILCF/ILAF envelopes, original ILJP/ILJM version-one framing, at most two sorted
chunks plus exactly one final Actors record, checked successor generations and
full-plan mark identity. Complete framing/order/count/retention/trailing scans
precede descriptor allocation; nested existing pure body decoders may allocate
bounded temporary records. Marks validate ordered receipts but establish no
filesystem action or durability proof. No capture/compare/publication/issuance,
recovery, quarantine, deletion or replay operation is implemented. No compiler,
tests, filesystem scenario, socket, callback, runtime, install or imported source.
Source/docs ready for independent review; parent owns compile-only verification.

M25 independent source review: root receipt bridge/two fixture bodies preserve
Failed visible receipts and NotAttempted unknown visibility, correlate reported
AFTER generations, and only add directory-unconfirmed blocked reasons. Six planner
fixtures reviewed for exact raw identity, observations/history/caps and blocked
proposals; two helper-shadowing source compile issues relayed to their owner.
Five protocol journal fixture bodies reviewed literal42/61/68-byte layouts,
borrowed byte identity, truncation/caps/order/generations and caller receipt flags
without required correction. No helper, callback, test or compiler was executed.

M25 final freeze: planner owner renamed make_plan and all calls, resolving both
shadowing issues; six final fixtures and planner contract now reviewed without
remaining correction. Root journal source review found none; five codec plus six
planner plus two receipt-bridge bodies total13, source reviewed only. Parent may
format/compile. Owned journal source and documentation are frozen.

## M26 bounded raw observation/recheck

Authored storage/src/host/observation.rs and M26_OBSERVATION.md. Exclusive existing
HostStore borrow/lock, private nonwrapping process-local session IDs and typed fixed
filenames. At most10 admitted captures/rechecks, upfront cap+1 read-byte reservation
without refunds, <=1024 actual File::read calls including Interrupted, fallible
buffers/paths, metadata/opened checks, retained raw malformed bytes/error prefixes.
Exact same-session complete-baseline rechecks return current evidence and preserve
baseline; no write, delete, codec inference, mutation authorization or durability
upgrade. Capability alwaysUnsupported and M25 adapter blocked reason remainstrue.
Root/ancestor/cooperating-writer trust and TOCTOU/blocking/physicalallocator limits
explicit. Also reviewed parent M25 private scan_mark lifetime elision unchanged
borrow semantics. No compiler/tests/FSscenario/socket/callback/runtime executed.

M26 final read-only review of protocol's five prospective observation bodies found
no correction: limits/IDs/credit preflight, raw exact/foreign rechecks, exhausted
read-prefix retention, metadata/nonregular Unknown results and selected plan/mark
malformed-byte preservation. Root and protocol production reviews found none.
Simulation original next-gameplay proposal reviewed without correction; no proposed
interaction owner is implemented here. Owned observer source/docs frozen. No
fixture/helper/compiler/runtime/filesystem operation was executed by this worker.

## M27 original bounded resident interactions

Authored resident_interactions.rs and M27_INTERACTIONS.md. Owner retains session plus
reserved FIFO; checked7*commands fanout/all neighbor coordinates and allocation
preflight beforeoneorderedapplystep; onlyownchangedresults createorderedduplicate
notices. Shared crate-private purepreflight supports latertrusteddispatcher without
forgeableeventadmission. Readonlydrain reserves wholeprefix1notice/2queries/1proposal
credits beforequeries, no refunds, returnslaterexplicitCASproposals withactualexpected
state; no autoapply/load/save/recursion. Cancelpending beforemutable session access;
constructionfail/fullblockedfinish returnownersinline, emptyfinish returnsdirtysession
custody. Logicalbounds, callercycles/dropresponsibility andoriginalpolicy limitsclear.
Eight simulationfixture bodies read-only reviewed no correction; Supported/belowMIN
branches source-only evidence noted. No compiler/tests/helpers/FSscenario/callback/
socket/runtime or externalgameimplementation/data imports.

M27 final fixture additions within the same eight bodies now cover Supported and
belowMIN Boundary: remaining-five drain10queries/1proposal and MIN+1 four-notice
prefix6queries with fourthtargetMIN error source-reviewed consistent. No execution.

## M28 bound-block independent world review

After M27 separate publication, authored M28_WORLD_REVIEW.md and reviewed root
prototype outsideCargo/Git plus seven protocol fixture bodies. Currentimmutable
Actors/Bindings token resolution/revision/actor-residency and originalsafei64
Chebyshev reach precedeonefilteredCASstep; ALLrequestedcommands conservative7n
preflight occurs beforeauthorityqueries. Wholeerrors preserve queue/world/notices/
credits; post-effect private index merge/reservedoutcomes have no wholefailure.
Allinvaliddispatch skipsworldstep, actors/inventory/revisions nevermutated/dirtyed.
No gamepermission/inventorycost/auth/reachparity claim. Seven initialfixture bodies
reviewed without correction; requestedmixedauthorization mappinghole evidence
pendingfinalreview. No compiler/helpers/tests/FSscenario/callback/socket/runtime.

M28 final draftfixtures8bodies source-reviewed without correction. Addedmixedlive/
revoked/live originalindices0/1/2 map serial0->1->2 inoneworldstep aroundrejectedmiddle,
14changednotices/3chargedoperations, unchangedactorrevisions. Addedzeroperdispatchcap
andstalerevisionboundarypreflight retainqueue/credits. OwnedM28reviewdoc frozen;
prototypepromotion/compile belongsparent. No source/helper/runtime execution.

## M29 lead-recorded milestone evidence

World team authored private bounded shape catalog, exact cell-center geometry and resident-only wrapper, with numeric/ownership/work proof; independent fixture/lead/protocol/simulation review found no required production correction. Eight new bodies compile only. No imported game shapes/data or observation/mutation/recovery execution.

## M30 lead-recorded milestone evidence

World team independently reviewed final selected-placement source, eight connected bodies and custody/owner/dirty/CAS contracts. No required correction. Original full reselection and unchanged target expectation separate geometry refusal from ordinary empty-shape target conflict. Actor/inventory state unchanged. Lead compile-only checks passed; no storage/observation/recovery or gameplay execution.

## M31 lead-recorded milestone evidence

World team implemented bounded snapshot/editor/session/interaction staging and two private counter/growth bodies, independently reviewed actor guard/joint wrapper and eight connected fixtures. No required production correction. Candidate BTree OOM remains precommitabort caveat; reserved seven notices and direct-ref install use no post-effect allocation/lookup. Lead compile-only checks passed; no FS/recovery/gameplay execution.
