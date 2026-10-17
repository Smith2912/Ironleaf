# Simulation and inventory delivery

This team authored original generic mutation policies for Ironleaf. It makes no
Minecraft gameplay, entity AI, tick-rate, registry, item metadata or stack-limit
compatibility claim. No public gameplay specification was used or needed.

## Public interface and policy

`Simulation::new(max_commands)` starts logical tick zero;
`Simulation::at_tick(tick, max_commands)` supplies a caller-owned initial
sequence. `advance(&mut world, &[BlockCommand])` returns ordered `BlockEvent`s or
an `AdvanceError`. A command contains signed `BlockPos`, expected opaque
`BlockState`, and replacement opaque `BlockState`.

The command count bound is caller-selected and includes conflicts/failures.
Zero permits empty advances only. A step checks this bound, checked tick
increment, and fallible event reservation before reading or writing the world.
An accepted empty step advances once. At `u64::MAX`, every further advance
fails unchanged. Tick numbers denote sequence, not elapsed time.

Commands run in slice order under exclusive mutable world access. A later
command observes earlier successful writes. Each emits precisely one outcome:
`Applied`, `Conflict`, or `WorldFailure` with read/write operation and the
shared world error. Failed reads never write; conflicts never write; failed
writes never emit success. The shared `BlockWorld` implementer must honor its
atomic failed-write contract. This is per-command atomicity, with continued
processing after failures, not batch rollback. Determinism assumes the same
initial world and deterministic `BlockWorld` implementation. A panicking or
contract-violating world is outside this API's guarantees.

`Inventory::new(slot_count, max_slots, max_count)` checks explicit slot and
count policy and reserves memory fallibly. Zero slots are valid; the count
limit must be positive. `Stack::new(ItemId, count)` rejects zero; its fields
are private. `set_slot` is explicit caller initialization/replacement, returns
the previous value and enforces the inventory count limit. It is not a
gameplay item-creation rule. Item identities are original internal numbers.

`transfer(source, destination, count)` moves between two slots of one inventory.
Both indices, distinctness, positive amount, source presence, checked source
subtraction, destination identity, checked destination addition and count bound
are validated before either slot changes. Empty source results become `None`.
Success returns a typed `TransferEvent`; failure returns a typed error and
preserves the entire inventory. No transfer allocation occurs. Cross-inventory
transactions, recipe rules, metadata variants, network authority and persistence
are not implemented.

## Evidence and review

`tests/contracts.rs` contains authored assertions for ordered compare-and-set,
same-position dependencies, conflicts, read/write failures, whole-step bounds,
tick overflow, empty advances, signed coordinate extremes, transfer conservation,
source exhaustion, every ordinary transfer rejection, checked count overflow,
initialization bounds and failed replacement atomicity. These sources are for
compile-only checking. They have not been executed. Allocation failure in event
reservation is handled before world access but no allocation-failure injector
was introduced. Inventory's `usize::MAX` reservation assertion describes a
representational capacity failure without allocating that many slots.

Source review: all command errors are selected before success publication;
event storage is reserved before mutation; count operations use checked
arithmetic; inventory commits only after validation; no unsafe blocks, runtime
I/O, clock reads, randomness, dependencies or external implementation code were
added. The integration lead owns compile evidence and shared Cargo files.

Read-only cross-team world review found no required correction: Euclidean
partition remains defined for signed coordinate extremes, reads do not load,
capacity rejection precedes sparse-entry mutation, existing-entry updates work
at capacity, default writes release an entry, and snapshots are ordered owned
copies. BTreeMap insertion and snapshot allocation use standard infallible
allocation behavior; policy capacity checks are not a process-wide OOM recovery
guarantee.

## Provenance

Inputs read were this branch's AGENTS.md, TEAM_CONTRACTS.md, PROVENANCE.md,
ironleaf-model's authored interface, Cargo metadata and the new world team's
source for cross-team review. The broader project's prior Pumpkin/reference
exposure described in PROVENANCE.md remains acknowledged; no legal clean-room
claim is made. This team did not read Pumpkin code, decompiled Minecraft,
JAR contents, vanilla assets/data or implementation translations. Authored
source and tests use the project's GPL-3.0-only license and Rust standard library.

## M1 original FIFO queue

Root exports `BlockCommandQueue` and `QueueError`. `new(max_commands)` fallibly
preallocates its full caller-selected maximum; zero is valid. `push(command)`
checks fullness and fallible reservation before inserting. Errors preserve
contents and FIFO order. The private storage cannot grow beyond the configured
bound through the public API. `commands`, `len`, `is_empty` and `max_commands`
expose immutable observations only.

`queue.advance(&mut simulation, &mut world)` borrows the existing contiguous
command slice, with no queue copying or draining. It clears the queue only after
simulation advance returns `Ok`, retains storage for reuse and returns the
ordered events. An accepted batch consumes conflicts and world failures as well
as successes. A rejected batch preserves every queued command, simulation tick
and world, including command-limit, tick-overflow and event-reservation failures
covered by Simulation's preflight contract. A panicking/contract-violating world
remains outside the guarantee. An empty accepted queue still advances one tick.

`tests/queue.rs` adds compile-only assertions for FIFO dependencies, consumption
of conflicts, reusable storage semantics, full/zero-capacity rejection, impossible
capacity reservation, retry after rejected advance, unchanged world access
counts and ticks, and explicit empty-step behavior. No test was executed. The
constructor's full reservation makes push-time allocation failure unreachable
under current valid public state; the fallible check remains before insertion.
Event-allocation failure has no injected test allocator, and preservation is
reviewed from the clear-after-`Ok` control flow. Lead owns compilation evidence.

M1 uses only the same original model/simulation contracts and revised
TEAM_CONTRACTS.md. No external implementation, release values, assets, gameplay
rules or vanilla compatibility claims were introduced.

Read-only M1 session review covered `ironleaf-java/src/profile.rs`, `session.rs`,
`status.rs` and frame encoding/decoding. No required correction found: schema
validation rejects negative/ambiguous values and invalid frame bounds; release
selection still requires evidence; all session errors/incomplete frames precede
phase commit; request/ping payload and ordering are explicit; login is unsupported;
JSON escapes quotes, backslashes and control characters and counts UTF-16 units
and bytes before reservation; both payload and response frame allocation complete
before session state changes. No socket or release ID was introduced.

## M2 independent snapshot codec review

Read-only review of the newly authored `ironleaf-world/src/snapshot.rs` found
no required source correction. The codec declares a 24-byte ILCS header and
10-byte entries; encode/decode offsets agree with magic, big-endian version 1,
zero flags, signed chunk x/z, opaque default state and u32 count, followed by
local x, signed y, local z and opaque state.

`encoded_size` checks entry policy, multiplication, header addition and byte
policy. Decode checks input byte policy, complete header, magic/version/flags,
count conversion and exact expected size before fallible vector reservation.
Consequently malformed count/length and trailing input cannot request unchecked
allocation. Entry slices are exactly ten bytes, so fixed offsets are safe after
the exact-size gate. Encode validates all entries and u32 count representation
before fallible output reservation. Neither codec operation mutates the snapshot
input or a world store.

`LocalBlockPos` derives field-order comparison `(x, y, z)` with signed i32 y.
Validation rejects x/z >= 16, default-valued entries, adjacent duplicates and
descending order. A repeated nonadjacent coordinate is rejected by the strict
order gate even if its error is classified as order rather than duplicate.
Signed chunk/y extrema use direct big-endian conversion, without arithmetic or
lossy casts. The decoder returns only after the whole entry stream validates.

Existing `restore_chunk` independently checks store bounds and default identity,
stages entries and commits after all returned-error validation. Its BTreeMap
allocation remains standard infallible allocation behavior, as documented above.
Codec allocation failure drops private staging and cannot change live state.
Existing queue advance borrows commands and clears only after accepted simulation
advance; restoring a chunk does not itself advance a simulation tick or consume
commands. No additional transactional restore-plus-advance guarantee is inferred.

This review used original code and the supplied internal codec contract only.
No compiler, tests, runtime, oracle or external implementation was used. Compile
evidence belongs to the integration lead; execution and allocator-fault evidence,
release compatibility and vanilla persistence remain unproved. M2 review changed
only this document, preserving all other teams' files.

The completed `tests/snapshot_codec.rs` was independently reviewed without
execution. Its seven test bodies describe the exact empty header, full signed
chunk/y and u32 state domains, every truncated prefix, trailing bytes, changed
counts, unknown identifiers, exact/below policy limits, hostile maximum u32
count and independent malformed entry bytes. Adjacent and nonadjacent duplicate
and signed descending-order cases agree with documented error precedence in
`docs/INTERNAL_SNAPSHOT.md`. Assertions include input preservation on rejected
encoding. No required test-source correction found. These assertions remain
unexecuted and do not establish allocator fault handling by execution.

## M3 independent NBT fixtures and review

This milestone changed only `crates/ironleaf-nbt/tests/nbt_contract.rs` and this
document. Nine authored synthetic test bodies describe types 1-12 with independent
scalar/array width bytes, both root modes, raw non-UTF-8 names/strings, duplicate
compound names, prefix/exact distinction, whole-input byte caps and transactional
Reader success/failure. Every shorter prefix of each complete type fixture, the
named root and duplicate-name compound is rejected by assertions in source.

Boundary fixtures cover -1, i32::MIN and zero array/list counts, End-typed positive
lists, unknown list types even at zero length, signed maximum positive counts,
checked array extent overflow/incomplete paths without constructing large data,
independent collection/string/tag caps, nested list accounting, compound immediate
child caps, root-inclusive depth 1/2 boundaries, depth 64/65 and invalid configured
depth 0/>64 even with empty input. Huge arrays have no supplied payload and huge
lists are constrained by tag-budget preflight. Errors are asserted by exact
variants at key policy boundaries; these are compile-only sources, never run.

Read-only review of `ironleaf-nbt/src/lib.rs` found no required correction.
`parse_reader` validates configuration and the full remaining-byte budget before
cloning/committing the borrowed reader (lines 85-94). `parse_exact` reports trailing
input after prefix traversal (71-75). Root type/name checks precede traversal;
payload slices and consumed lengths are derived from monotonically shrinking
borrowed input (102-127). Scalars use widths 1/2/4/8; arrays use checked count
multiplication before borrowed take (196-200). List work is limited by collection
and remaining tag budgets before iteration (203-226). Compounds check child count,
depth and tags before name/payload traversal (229-247). Depth is independently
hard-capped at 64, all counters use checked arithmetic where growth occurs, and
End markers do not count as tags. No parser heap allocation, AST, unsafe code,
world mutation or interpretation of raw names occurs.

The tests were authored from the frozen M3 contract; the new parser and
`docs/NBT_CONTRACT.md` were subsequently reviewed for API/error agreement. No
external NBT implementation, game asset or decompiled source was read. Historical
specification provenance belongs to the parser team's ledger; this test/review
team did not independently browse or claim release verification. Earlier project
reference exposure remains acknowledged. Lead owns compilation evidence; no
compiler, test, runtime, oracle or installation was executed by this team.

## M4 original modified UTF-8 and typed-view review

This milestone authored only `ironleaf-nbt/src/text.rs`, `tests/text.rs`,
`docs/MODIFIED_UTF8.md` and this append. Lead owns module integration. The frozen
API supplies byte/unit limits, canonical and documented DataInput group modes,
a privately constructed immutable borrowed view, exact u16-unit iteration,
fallible scalar iteration and allocation-free unit equality. Validation counts
units before each group, checks complete widths and continuation bytes, and
applies mode-specific encoding rules. Surrogates remain accepted units; scalar
conversion uses Rust `decode_utf16` errors rather than replacement text.

The optional u16-prefixed Reader helper checks declared byte policy before body
take and commits its clone only after successful validation. It bounds the body,
not all remaining transport bytes; every failure preserves the original cursor.
Eight synthetic test bodies describe boundary units, encoded/literal NUL,
overlong mode differences, surrogate pairs/unpaired errors, shortened groups,
continuation/lead rejection, byte/unit budgets, immutable borrowing, equivalent
unit sequences and prefixed success/transport/validation rollback. No body ran.

Java 25 DataInput's public modified UTF-8 and readUTF prose were consulted;
`MODIFIED_UTF8.md` links the precise sections and records exposure to displayed
decoding expressions without copying or mechanical translation. No JDK
implementation, external codec, game asset or runtime oracle was used. Modes
implement the owner's frozen policy; DataInputCompatible names documented group
acceptance and does not establish Java runtime or 26.3 compatibility. Code and
fixtures remain original GPL-3.0-only; prior exposure remains acknowledged.

Read-only review of `ironleaf-nbt/src/views.rs` found no required correction.
Exact/reader entry points validate structure before typed construction (45-66),
and no public conversion from forgeable ParsedRoot exists (69-71). Private
container fields preserve validated provenance. Child boundary traversal retains
absolute depth and caller limits (105-113); list errors fuse iteration (145-156),
compound errors/End fuse iteration (215-227), and array get uses checked index
multiplication/addition before slicing (236-240). Numeric bit patterns and raw
names/text are preserved; lookup compares raw bytes and unique lookup scans for
duplicate names. Lazy traversal may revisit nested bytes and caller-requested
repeated iteration repeats bounded work; no global lifetime work quota is claimed.

Source review and fixtures do not establish execution evidence. Lead owns
compile validation; no compiler, tests, server, client, installation or oracle
was executed by this team. Text validation/iteration allocates no heap memory,
so no allocation-failure error or allocator-injection claim was introduced.

## M5 canonical modified UTF-8 writer and storage review

This milestone authored only `ironleaf-nbt/src/text_write.rs`,
`tests/text_write.rs`, `docs/MODIFIED_UTF8_WRITE.md` and this append. Lead owns
module integration and compilation. The writer accepts immutable raw u16 units,
measures checked canonical body bytes, enforces byte/unit policies, validates
prefix representation and output capacity, then emits into caller-owned memory.
All returned errors precede every mutation; unused output tails remain untouched.
It allocates no heap memory and performs no scalar or replacement conversion.

Seven independently authored synthetic test bodies describe canonical byte
boundaries, NUL and supplementary/unpaired units, paired unit validation,
prefixed reader pairing, all shorter output capacities, byte/unit policy failure
atomicity, empty writes, 65535/65536 body lengths and compatible-byte spelling
normalization. Large fixture allocations exist only in test source. No test ran.
Checked arithmetic failure branches were reviewed but cannot be exercised with
small practical input slices. Unit round-trip does not claim byte spelling
preservation after permissive decode and canonical encode.

Java 25 DataOutput.writeUTF public prose was read at the precise link recorded in
MODIFIED_UTF8_WRITE.md. Displayed encoding expressions were visible, with no
copying or mechanical translation; the authored emission uses base-64 digits.
No JDK source, external codec, game asset, decompiled code or runtime oracle was
used. GPL-3.0-only and the existing prior-exposure acknowledgment apply.

Read-only review of `ironleaf-storage/src/lib.rs` found no required correction.
The writer validates count, checked size, entries and output capacity before its
first byte write (59-73). Fixed field names independently total 86 unnamed or
101 named bytes, with 45 bytes per entry, matching the measured constants.
Named mode uses the exact original root name; unnamed mode requires a compound.
The reader validates all root structure before typed schema traversal (154-162),
rejects unknown, duplicate, missing and wrong-type fields, checks version and
long-to-u32 state ranges, and requires compound list elements. Derived parser
tag budget `6 + 5 * entries` and depth four agree with the schema. Independent
entry count is checked before fallible output-vector reservation (185-187).
Semantic entry validation precedes snapshot publication (189-196). Neither
operation accesses or mutates a live store, and writer failures leave output
unchanged. Source review does not establish runtime or allocator-fault evidence.

No compiler, tests, server/client, install or release check ran in this team.
Original-record and text policies introduce no vanilla storage or Java-runtime
compatibility claim. Integration lead owns the remaining compile gate.

## M6 one-chunk edit ownership and checkpoint review

This milestone authored only `ironleaf-integration/src/edit_owner.rs`,
`tests/edit_owner.rs`, `docs/EDIT_CHECKPOINT.md` and this append. Lead owns module
integration, host composition and compilation. The editor privately owns one
bounded resident world and one-command simulation. Initial snapshots are restored
through existing independent validation; fresh owners are dirty/no generation,
stored owners require nonzero generation and start clean. Only changed Applied
writes advance revision/dirty; accepted failures/conflicts/no-ops still advance
logical simulation ticks. Wrong-chunk and exhausted counters reject before edits.

Private checkpoint tokens hold canonical owned snapshots, revision and expected
generation, with immutable getters. Validation compares metadata then complete
current snapshot contents, preventing same-metadata/different-data cross-editor
acknowledgment. Acceptance revalidates, checks nonzero next generation and checked
generation increment, then updates visible generation and clears dirty only on a
durable acknowledgment. Failed/stale acceptance preserves owner state. Snapshot
capture/comparison retains the existing standard infallible allocation scope.

Eight integration test bodies and one private counter-boundary body describe
initial states, changed/conflicting/no-op/failing edits, wrong-chunk rejection,
stale and cloned tokens, durable versus visible acknowledgments, generation
errors/overflow, canonical snapshots, cross-editor different contents, revision
overflow and simulation tick overflow. No production counter setters exist;
private test setup reaches exhausted counters. All bodies remain unexecuted.

Read-only review of `ironleaf-storage/src/host.rs` and integration checkpoint
composition found no required correction under the stated trusted stable root
and cooperating-writer assumptions. Generated coordinate filenames cannot
introduce path components; existing root/file checks reject symlinks and require
ordinary files. Checked limits and fallible input reservation precede bounded
reads (115-143). Generation reread/CAS, snapshot encoding and temp checks precede
publication (156-172); temp write/flush/file sync finish before closed-file rename
(173-187). After successful rename, directory-sync uncertainty is a durability
report rather than a precommit error (188-201). Synchronous checkpoint composition
validates tokens before HostStore commit and separately reports owner rejection
after publication, preventing a misleading no-write error. Missing load is
explicit rather than silently creating empty replacement state.

This source review does not establish filesystem race resistance against
noncooperating processes, crash recovery, Windows/Unix replace semantics or
actual sync durability. Stable trusted roots/ancestors and stale-lock/temp manual
recovery remain host limitations. No filesystem operation, compiler, test, server,
client, install or runtime oracle was executed by this team. Work used only the
branch's original contracts and frozen owner requirements; no external game code
or assets were read. Existing provenance and GPL-3.0-only remain applicable.

Integration `tests/checkpoint.rs` was also reviewed as unexecuted source: its
single vertical-slice body describes edit/publish/reload, disk generation CAS,
owner stale-token rejection before publication, durability-dependent dirty state
and reopening after lock release. No required source correction found. Public
`accept_checkpoint` trusts caller-reported durability; it is not an authorization
barrier against invented reports. Rename failure may have ambiguous filesystem
visibility; unchanged editor metadata on HostError does not prove unchanged disk.
The owner documentation requires manual inspection and validated generation
reread before resolving uncertain publication, and records no automatic retry.

## M7 independent host lifecycle fixture source and review

This milestone changed only `ironleaf-integration/tests/lifecycle.rs` and this
append. Six independent source-only test bodies describe absent operations and
missing loads, explicit creation/editing, blocked finish recovery with full dirty
resident/revision/token/writer-lock retention, stale owner checkpoint rejection,
visibility acknowledgment and conditional directory-uncertainty dirty unload
rejection, explicit discard, clean reload and finish. They additionally describe
existing/corrupt record preservation, occupied rejection before I/O including a
corrupt other chunk, and zero-entry mutation/load capacity boundaries. Tests use
the final direct `LifecycleError::Host`/`Edit` load mapping; checkpoint remains
the coordinator wrapper. Blocked finish results are explicitly recovered rather
than automatically converted into discarded error messages.

Fixture directories are uniquely named and acquired only by successful create,
with at most 32 collision retries. Cleanup owns only that successfully created
root, and fixture host limits are finite. No fixture code, filesystem operation,
compiler or test was executed; these bodies are for lead compilation only.

Read-only review of production `src/lifecycle.rs` found no required correction.
Private store/resident ownership prevents mutation escape. Load/create guards
reject any resident before host reads; absence is explicit and corrupt records
are not replaced. Validated editor construction finishes before resident
assignment. Edit/prepare/checkpoint delegate to their bounded owner/coordinator,
with direct Host/Edit load errors and preserved Checkpoint distinctions. Require-
clean unload checks dirty before removing the resident; explicit discard only
removes memory and never publishes or deletes files. Finish returns the whole
dirty lifecycle including its held lock, or transfers HostStore for clean/absent
state without I/O. There is no automatic save or dirty eviction.

The frozen original contracts and this branch's authored APIs informed these
fixtures; no external implementation, game data or decompiled code was read.
Existing provenance and GPL-3.0-only apply. Source assertions and review are not
runtime evidence for directory durability, filesystem behavior or crashes, and
Rust dropping a lifecycle is still not a persistence barrier. Lead owns compile
validation and publication gates. HOST_LIFECYCLE.md was reviewed against the
final source; direct error layers and clean reload's lack of retroactive
directory-sync evidence are accurate.

## M8 original operator runner and independent fixtures

This milestone authored only `ironleaf-host/src/runner.rs`, `tests/runner.rs`,
`docs/OPERATOR_RUNNER.md` and this append. Lead owns shared types, module/Cargo
integration and compilation. `run_commands` checks whole-batch command count and
fallibly reserves actual outcome capacity before any lifecycle action. It emits
one zero-based indexed result per serial command and continues after lifecycle
errors. Status inspects metadata without I/O; create/load success is conditional;
edit retains conflict/world-failure events; checkpoint freshly prepares a token;
unload forwards only its explicit policy. It keeps the lifecycle borrowed and
does not introduce finish, automatic save/load or retry.

`run_input` parses the whole supplied input before handing commands to the runner.
Invalid suffixes, parser policy/reservation rejection and runner reservation
failure cannot apply earlier commands. Accepted batches have per-command behavior,
with no rollback promise after a previous command succeeds. Standard host I/O,
uncertain publication and allocation/termination limitations remain explicit.

Four independent source-only fixture bodies cover ordered continuation,
NoResident and dirty-unload errors, zero-entry capacity failures retained as edit
events, conflict events, checkpoint/unload durability branches, explicit discard,
reload, empty/status commands, whole-batch count rejection and invalid-suffix
snapshot/tick/disk preservation. Fixture creation has 32 bounded collision attempts
and cleanup owns only its successfully created root. No fixture code, filesystem
operation, compiler or test executed; outcome reservation and actual-count
allocation are reviewed in source without fault injection.

Read-only review of `host/src/parser.rs` and OPERATOR_COMMANDS.md found no required
correction: input/raw-line/ASCII/control bounds, fixed six-token storage, strict
signed/unsigned grammar and checked conversion agree with frozen requirements.
The allocation-free first pass validates/counts all accepted lines before actual-
count reservation; the second pass is deterministic over immutable borrowed input.
World review of runner/source fixtures found no required correction. Work used
only this branch's original contracts with existing provenance/GPL-3.0-only,
without external implementations, game assets or Minecraft compatibility claims.

## M9 independent bounded world-session fixtures and review

This milestone changed only `ironleaf-integration/tests/session.rs` and this
append. Seven independent source-only fixture bodies describe cross-boundary
negative/zero chunk routing, aggregate growth rejection, conflict/no-op admission,
deletion releasing capacity, per-chunk write failure retained as a failure event,
serial continuation and local versus global ticks. They also describe whole-step
count rejection, empty step advancement, aggregate-load rejection preserving disk,
resident guards before corrupt-target I/O, dirty unload rejection and complete
blocked-finish recovery with both tokens, counters and writer lock retained.
Hard resident cap three is invalid while a configured zero capacity remains valid.

The sorted independent-checkpoint fixture inserts chunks in reverse order, then
uses an owned existing temp file to reject the later publication. It verifies
that the first visible generation/report remains accepted, the later editor
remains dirty/unpublished, the blocker is not removed, and previously published
content can be reloaded cleanly. This is a TempExists failure fixture, not a
generation-conflict or all-chunk atomicity claim. Fixture roots have at most 32
exclusive acquisition attempts and cleanup owns only successfully acquired roots.
No test, filesystem fixture, compiler or program executed in this team.

Read-only review of `integration/src/session.rs` found no required correction.
The fixed hard resident cap is two, bounded reservation occurs at construction,
and private sorted residents prevent mutable-editor/store escape. Vacant checks
precede load/create I/O; load checks aggregate and per-editor bounds before
insertion. Aggregate accounting stages only expected-matching changed mutations;
it commits counters only for changed Applied events, preserving counts on
conflicts, no-ops and per-chunk failures. Step count, checked sequence and actual
outcome reservation precede step/world mutation. Checkpoint-all preallocates and
processes sorted coordinates independently; later errors do not roll back prior
reports. Unload stages count subtraction and dirty policy before removing a
resident; finish returns the complete dirty owner inline without allocation.
Unloaded block reads never touch disk or load state.

Counter-overflow and allocator-failure paths remain source-reviewed without
injected execution. Host trust, blocking I/O, uncertain publication and OOM
limitations remain inherited. Frozen original contracts and authored branch APIs
informed the fixtures; no external implementation/assets/decompiled code was read.
Existing provenance/GPL-3.0-only apply, with no gameplay or release parity claim.
M10 integer-cell movement was proposed separately; no M10 source was written
before M9 publication.

## M10 bounded integer-cell point movement

Added `sim/src/movement.rs`, eight pure authored fixture bodies in
`sim/tests/movement.rs`, and `MOVEMENT_CONTRACT.md` after the lead confirmed M9
publication. The frozen API is `move_point(&mut BlockPos, MotionDelta,
MotionLimits, query, solid) -> Result<MotionReport, MotionError>` with X/Y/Z axis
order. Checked wide unsigned Manhattan distance and all requested endpoints
precede callbacks. The initial cell query is mandatory, even for zero delta;
each query checks its budget before invocation. Solid cells stop only their axis.
The actor is staged and committed only on success; all returned errors preserve
it, while caller callback effects remain visible. Production performs no heap
allocation or loading, and uses no built-in block-state solidity assumptions.

Source review covers signed extrema including i32::MIN, zero/exhausted query
budgets, solid starting cells, collision continuation, exact visited order and
unavailable-cell rollback. Lead source review reported no finding. Independent
world-team review of production and eight pure fixtures also found no required
correction. Read-only review of the session adapter and four connected fixtures
found no required correction: signed chunk-boundary traversal, obstacle axis
continuation, unavailable and budget rollback, unchanged checkpoint tokens,
session steps, counts and revisions align with the policy. Connected fixture
roots use at most 32 exclusive acquisition attempts and cleanup only owned paths.
No compiler, test, program or filesystem fixture
was executed by this team. The lead owns module exports, the session adapter,
compile-only validation and publication. This original point policy does not
claim Minecraft AABB, physics, entities or tick parity; no external implementation,
decompiled code or imported game data was used. Existing provenance/license and
unproved runtime gates remain unchanged.

## M11 narrow handshake/status candidate fixtures

Added eight independent authored fixture bodies in
`java/tests/java26_3_candidate.rs` after the parent froze the candidate API and
provided bounded factual field/string/framing excerpts. The vectors are authored
source, not captured traffic, imported schema data or runtime comparison. They
cover exact protocol777 handshake bytes, serverbound request/clientbound response
IDs, one-frame consumption with concatenated input, port0/65535 big-endian values,
and signed i64 minimum/-1/zero/maximum ping echoes and closure. They exercise
incomplete transport versus complete malformed fields, wrong sequencing, exact
payload consumption, negative string lengths, strict protocol mismatch, explicit
unsupported login/transfer and generic target resolution remaining fail-closed.

Hostname fixtures independently reach 255 UTF-16 units, 765 UTF-8 bytes and a
supplementary-character boundary; excess units/bytes and nonstandard UTF-8 fail
without phase change. Response fixtures cover JSON escaping, exact/below output
byte and frame caps, exact/below32767 output units and invalid player counts,
with phase commitment only after successful output construction. Caller caps
must be positive and may reduce but never exceed the pinned maxima.

Read-only review of candidate/schema/session/status allocation and phase boundaries
found no required correction. World-team independent source review of all eight
fixture bodies also found no required correction. No compiler, test, client,
server, program or filesystem fixture executed in this team. The lead owns
compile-only checks and publication; runtime acceptance, rights/provenance and
unsupported gameplay/transport gates remain unproved. Existing strict VarInt,
exact protocol match, request-before-ping, echo and close behavior are original
policies, not claims about Java runtime acceptance. No external implementation,
decompiled code, full datasets or game assets were read or imported here; the
parent-owned M11 evidence ledger records the reference confidence and scope.

## M12 bounded socket-free candidate stream fixtures

Added ten independently authored source fixture bodies in `java/tests/stream.rs`.
They cover construction/admission caps and whole-push rejection, fragmented
multi-byte frame prefix/body input, coalesced handshake/request/ping drain with
trailing-input discard, zero/exact/short processing budgets, retained byte credit
through partial acknowledgement, frame-slot backpressure and front-only
acknowledgement errors, clean/truncated EOF, full incomplete receive capacity,
oversized generated output, malformed input after earlier accepted actions and
transport abort. Zero budget defers EOF observation. Malformed frame headers are
decoded before queue backpressure, while complete payload errors defer until a
response slot is available. Previously acknowledged output cannot be undone.

Read-only production review found no required correction. Input capacity is
reserved at construction; pushes reject before extension, and private buffers
remain bounded by frozen limits. Output queue slots and exact retained-byte credit
precede staged candidate commitment/input removal. Unsent counters decrease on
partial acknowledgement while retained credit decreases only on whole-frame pop.
Reports count accepted frames/consumed bytes independently from discarded suffix
bytes. Fatal closes clear pending input/output; clean EOF and completed pong drain
owned responses. Abort discards all buffered state without socket or world work.
Frame and byte budgets bound each call; repeated caller retry work remains caller
policy. Response creation remains fallible and is staged before phase commitment.

Lead source review and independent world/protocol review of all ten fixture bodies
found no required correction. No compiler, test, socket, client/server, program or filesystem
fixture executed by this team. The lead owns compile-only checks and publication.
These source fixtures prove no runtime release acceptance or transport behavior;
the original strict candidate policies and M11 evidence confidence remain. No
external implementation, decompiled code, schema data or game assets were read or
imported here.

## M13 caller-transport callback driver fixtures

Added ten independent scripted fixture source bodies in `java/tests/driver.rs`.
The scripts are bounded authored byte vectors and callback outcomes, with no
socket, file, timer or imported capture. Source cases cover scratch construction
bounds, fragmented/coalesced exchange, exact front offers after partial writes,
shared per-call processing/read/write operation and byte budgets, zero processing
budget read suppression, Pending direction suppression without same-call retry,
backpressure read gating, clean EOF drain, truncated EOF discard, read/write
faults, zero/oversized callback counts and already-closed no-callback behavior.
Earlier valid externally acknowledged bytes remain visible after later fault.

Read-only driver production review found no required correction. Private initialized
scratch is bounded and constructed with fallible reservation. Processing precedes
I/O, remaining processing budgets are shared across loop iterations, and output
front writes take priority when permitted. Offered callback slices are clamped by
scratch/input/front bounds and remaining byte credit. Operation credit is charged
before each callback; only validated nonzero byte counts are charged to byte
totals and acknowledged/pushed. Pending suppresses that direction for the call.
No reads occur while processing budget or output backpressure prevents progress.
Faults clear pending buffered state; prior external effects cannot be rolled back.
The read-only stream accessor does not expose a mutable buffering escape.

Independent world/protocol read-only reviews of all ten driver fixture bodies
found no required correction. World driver-contract documentation was reviewed
without a finding. No callbacks, tests, compiler, socket, client/server, program or
filesystem fixture executed by this team. The lead owns compile-only validation
and publication. Callbacks must honor offered spans and return without blocking;
the driver cannot impose timing or undo arbitrary callback effects. This original
driver does not establish runtime interoperability, fairness, release acceptance
or gameplay behavior. No external implementation, decompiled code, full dataset
or game asset was read or imported; existing provenance/license remain.

## M14 bounded connection ownership fixtures

Added ten independent authored manager-script fixture bodies in
`java/tests/connections.rs`. They cover aggregate reservations and the separate
1320-byte transient allowance for the small fixture candidate, checked aggregate
overflow and reduced-cap rejection, zero/full admission returning the unchanged
transport without callbacks, stale handles and generation advancement, invalid
handles, sparse-slot/zero-visit cursor behavior, complete-cycle starting-owner
rotation with scarce global read credit, shared local/global byte/frame credits,
pending one-visit behavior, clean output drain followed by explicit retirement,
cancellation discarding buffered input/output while retaining transport ownership,
event-slice capacity and discard-counter overflow rejection, untouched event
suffixes and retirement exactly once. Allocation/generation-exhaustion fault
injection remains unexecuted; no artificial public access to private slots exists.

Read-only final production review found no required correction. Configuration,
checked aggregate products and transient allowance precede table allocation;
admission stages a bounded driver before inserting owned transport. Handle checks
validate slot, live ownership and generation. Retirement requires a closed stream
with no queued output; it returns the transport and advances or exhausts the slot
generation. Fixed visits count vacant slots, visit each slot at most once, and
complete cycles rotate the next start to share scarce aggregate opportunity.
Partial sweeps retain the next unvisited cursor. Event and discard-counter capacity
preflight precedes callbacks/cursor mutation; each driver's credit is clamped by
both local limits and remaining aggregate credit. No ownership is implicitly
retired or removed during sweep, cancellation or inspection.

Lead, world and protocol fixture source reviews found no required correction.
The lead's panic-helper lint concern was resolved
with an explicit result match. No callbacks, tests, compiler, sockets, programs,
client/server or filesystem fixtures executed by this team. The lead owns
compile-only validation and publication. Fair visit opportunity does not guarantee
transport timing or progress. M15 login facts replace the earlier time-policy
proposal; no such policy implementation was written. All scripts and tests are
original bounded source fixtures with no imported implementation, decompiled code,
schema data or game assets. Existing provenance/license and runtime gates remain.

## M15 pure login payload codec fixtures

Added eleven independent source fixture bodies in `java/tests/login.rs`, using only
the parent's bounded factual field excerpts after the M14 publication boundary.
Literal payload vectors cover all five serverbound and six clientbound roles,
with direction IDs separate from encoded payloads, ordered UUID bytes, signed
non-ZigZag VarInts, property/signature order and the mandatory trailing session
UUID. These are authored vectors, not captured traffic or imported schema files.
Encoder comparisons against literal bytes supplement round-trip assertions.
The final wide-cap body independently assembles profile-name and Identifier
32767-unit exact/overflow payloads, property value32767/name64/signature1024
boundaries (including512 supplementary signature characters), and each decoder's
one-unit overflow rejection before the one-million-byte operator payload cap.

Fixtures cover nonzero Boolean acceptance and canonical 0/1 output, optional
absence versus present-empty data, false-option trailing rejection, every
truncated prefix of fixed layouts, unknown IDs and exact trailing payload checks.
Array cases accept keys above512 bytes, apply operator caps, reject negative/huge
lengths and enforce the separate5120-byte cookie cap. String cases cover UTF-16
and three-times-byte boundaries, supplementary characters, invalid standard UTF-8,
the server-ID20 limit and disconnect262144-unit/786432-byte edge. Property lists
cover16/17, order, negative counts and field caps. Independent payload/rest caps
and invalid limits reject decoding/encoding; identifier and JSON syntax remain
unvalidated strings as specified.

Read-only codec review found no required correction: borrowed decode performs no
heap allocation, the fixed private property array limits loops, checked count-only
encoding validates before fallible output reservation, and output excludes IDs and
framing. Debug formatting redacts packet/property contents. The separate login
gate and its three parent-owned fixture bodies were reviewed without a finding:
only a valid hello advances to AuthenticationBlocked, malformed/unexpected input
preserves AwaitHello, close is terminal, and no authentication bypass exists.

Independent world/protocol review of all eleven codec bodies found no semantic
correction. Codec contract documentation was reviewed without a finding.
A preliminary lead compile check found a fixture borrowed temporary;
it was corrected by binding the dynamic byte array before decode. No tests,
compiler, callbacks, authentication, crypto, fetch, clients/servers or programs
were executed by this team. The lead owns final compile-only validation and
publication. Authentication, encryption, compression, negotiation, configuration,
transport integration and runtime release acceptance remain unsupported/unproved.
No external implementation, decompiled code, full dataset or assets were read or
imported here; parent evidence confidence and existing provenance/license apply.

## M16 numeric and original terrain source fixtures

Added five fixture bodies in `world/tests/java_numeric.rs` and five in
`world/tests/generation.rs`. Numeric expected values were derived by written
integer arithmetic from the frozen public-spec contract, without executing a
helper, Java oracle or test. Seed A=25214903917 gives state0, then11 and
277363943098, whose high32 bits are4232237. State1 advances to25214903928 with
high31 bits192374. The explicit product A*A+11=635791379543541942900 decomposes
as2258784*2^48+205749139540596, whose high32 bits are3139482720. Negative seed
masks, invalid bit widths, two-draw long composition, power/non-power bounds,
zero/invalid draw budgets, rejecting final residue groups with unchanged PRNG
state, signed floorDiv/floorMod and MIN/-1/zero branches are covered in source.
The signed-low nextLong edge additionally uses hand base65536 multiplication:
state1 limbs[2676,46176,47904] times A limbs[58989,57068,5], plus11, produce
low48 limbs[43887,20792,54489]. State2 is234029835660143, high32 is3571011896
or signed-723955400. The expected signed composition uses literal words and
asserts that unsigned-low composition would differ by exactly2^32.

Terrain fixtures use only the original column policy. At seed0/global(0,0), the
original mix is0; hand-derived next31=1569741360 makes power bound4 choose height2.
The fixture independently expects local origin entries y=-3,-2. Other source
cases cover repeatability, strict canonical entry ordering/local coordinates,
exact/below sample/draw/entry caps, empty range, equal default/fill state, negative
chunks, vertical signed extremes, legal chunk-coordinate edges and conservative
overflow/invalid-span rejection. No vanilla chunk or gameplay data is expected.

Read-only numeric/generation production review found no required correction.
PRNG draw-cap failures stage and preserve state; accepted residue-domain arithmetic
avoids signed overflow, floor division handles the exceptional wrapped Java case,
and terrain samples into fixed256 storage before exact-count reservation and
canonical sorting. Coordinate/span checks precede sampling; default-equal fill
still samples but emits no default entries. The lead's generated-editor adapter
and two connected fixtures were reviewed without a finding: tighter editor cap
precedes staging, new owner is dirty/revision0/unpersisted, origin collision then
CAS removal advances the checkpoint token, and unavailable neighboring reads
preserve the actor without loading. World independent review of all ten bodies
and the final signed-low-word edge found no required correction, including the
hand-calculated limb carries2408 and43893.

No compiler, tests, numeric helper/oracle, callbacks, program, client/server or
filesystem fixture executed by this team. Lead owns compile-only checks and
publication. The primitive specification and original resource/mix policies are
distinct; runtime Java numeric equivalence and terrain/gameplay acceptance remain
unproved. No external implementation, decompiled code, full dataset or game assets
were imported. Existing provenance/license apply.

Parallel read-only M17 provider-contract review found no required correction:
planning evidence defaults unverified, request/response shapes are bounded/private,
exact binding/name/UUID validation produces a private correlation claim, redacted
Debug preserves content, and no gate consumer/provider implementation/invocation
exists. Caller/provider Verified assertions establish no authentication permission.

## M17 generated session admission and connected fixtures

Added six independent source fixture bodies in
`integration/tests/session_generation.rs`. They connect two original generated
chunks across the negative/zero boundary to read-only point movement, conflict and
changed compare-set events, dirty revision/token state, checkpoint generation,
durability-dependent unload and clean stored reload. Further cases cover occupied
and resident-cap rejection before generation/corrupt host probing, malformed
snapshot shape and per-chunk caps before host reads, aggregate-cap clipping before
staging, zero-entry equal-default generation, existing stored chunk preservation,
and dirty finish returning the complete owner for explicit discard. Source fixture
roots use at most32 exclusive acquisition attempts and clean only owned paths.
The record byte allowance is65536 for at most512 entries; it does not introduce a
game storage limit or assume an exact generated density.

Read-only production review found no required correction. Vacant capacity checks
remain read-only; generation clips to remaining aggregate/per-chunk credit before
sampling/reservation. Snapshot admission stages validated owner shape/counts before
host read, rejects existing/corrupt records without replacing residents/files,
and inserts/accounting only on successful absence. Generation changes neither
session steps nor persisted generations. Existing map/snapshot infallible allocator
scope remains inherited; no new runtime OOM guarantee is claimed. Checkpoint
uncertain-directory durability keeps owners dirty until explicit policy permits
unload, while later load reads visible stored generation as clean.

World independent connected fixture review found no required correction. The provider
planning/correlation module and four lead-owned auth fixture bodies were also
reviewed without a finding: default evidence, validated borrowed shapes, exact
attempt/name/UUID matching, request-limit revalidation and redacted debugging
produce no authentication transition. Caller/provider assertions remain separate
from actual verification; the LoginGate stays AuthenticationBlocked.

No compiler, tests, programs, filesystem fixtures, callbacks, HTTP/service requests,
authentication, crypto or clients/servers executed by this team. The lead owns
compile-only validation and publication. Original terrain/storage policy and
source consistency do not prove vanilla generation, authentication or runtime
interoperability. No external implementation, decompiled code, full schema data or
assets were read or imported; existing provenance/license and unresolved gates
remain.

## M18 scheduler custody and caller-command simulation seam

Added nine source fixture bodies in `integration/tests/generation_jobs.rs` and
`M18_SIMULATION_INTEGRATION.md`. They cover inline returned owner on constructor
or finish failure, bounded duplicate/admission intent, pending/staged/committed
cancellation, globally unique foreign/stale tokens, atomic work preflight versus
charged generation failure, conservative successful credit reservation, staged
entry bounds and release, failed host commit preservation, mutable-session access
invalidation, unavailable point movement before commit and collision/CAS/token/
checkpoint/reload after commit. The ninth fixture stages two individually fitting
snapshots against aggregate resident capacity equal to their larger positive entry
count: first commit succeeds, second retains its stage after aggregate rejection,
and the prior dirty checkpoint token remains unchanged.

Read-only scheduler production review found no required correction. Fixed job
storage is reserved before ownership succeeds; private global checked token IDs
are never wrapped or reused. Stage credits are precharged and failures preserve
pending state; AlreadyStaged preserves the stage. Commit reserves its transient
copy fallibly before consuming admission, removes the job only on success, and
rechecks resident/disk conditions. Mutable session escape explicitly clears every
job before returning access. Finish and failed construction return entire custody.
Read-only review of the lead's SessionCommandQueue, internal frame-enqueue helper
and five connected bodies found
no correction: whole-step failure preserves FIFO and session; accepted ordered
commands consume even per-command errors; explicit mutation access invalidates
remaining jobs; generated resident edits remain dirty and revisioned. Incomplete,
malformed and backpressured original internal frames preserve queued intent;
decode completes before admission and enqueuing advances no simulation state.
Nine scheduler plus five queue bodies make fourteen connected source fixtures.

World independently reviewed all nine scheduler bodies and final additions without
a finding; protocol review requested. Source roots have bounded32
exclusive acquisition attempts and cleanup only owned paths. No compiler, test,
filesystem fixture, callback, program, network, auth or crypto executed by this
team. The lead owns compile-only checks/publication. Pending/staged terrain is not
resident; original point movement and commands connect only after commit and
explicit access. Original contracts and prior allocator/provenance/license/runtime
limits remain; no game data, external implementation or decompiled code was used.

## M20 original actor intent dispatcher

Owned `integration/src/actor_intents.rs`, `integration/tests/actor_intents.rs`, and `docs/M20_ACTOR_INTENTS.md`. Authored nine independent fixture bodies, first staged outside Cargo discovery until M19 publication 7c38b3ffb1ff09f661603991089a52795d186d00. No shared exports or Cargo edits. Exact thirteen-byte structural fields contain no actor identity, handle, authorization, revision, UUID, or caller motion limits; trusted host association remains external. FIFO dispatch preflights count, checked step/query arithmetic, credits and result reservation before charging or actor attempts. Accepted typed failures consume intent and conservative reservations; previous successful operations remain committed. Empty steps and explicit pending cancellation are original caller policies, not authority/replay claims.

Read-only reviewed frozen actor ownership methods and matching reports; no interface blocker. Root and protocol read-only production reviews reported no required correction. Nine fixture bodies cover literal signed/unsigned boundaries and every truncation prefix, generated collision plus count-preserving transfer, revision dependencies/failures, insufficient credits and count/overflow preflight preservation, queue fullness/cancellation/empty acceptance, stale/reused/foreign handles, unavailable movement, query/distance rollback. Filesystem fixture roots use bounded32 acquisition and only owned-path cleanup. No source fixture, callback, filesystem scenario, test, compiler, helper/oracle, runtime or server was executed by this worker. Allocation failure and private counter exhaustion remain source-only gates.
Final world-team read-only review of all nine M20 fixture bodies reported no required correction; protocol independently reviewed all nine and contract documentation with no blocker. Owned source and documentation are frozen for parent formatting and compile-only validation.

## M21 original actor checkpoint owner

Owned actor persistence additions in `integration/src/actors.rs`, new `integration/src/actor_checkpoint.rs`, and `docs/M21_ACTOR_CHECKPOINT.md`; no shared module/Cargo edits. Actors global change revision is checked before admission, retirement, movement callbacks and inventory transfer, committed only on success. Incoming admission custody is retained on overflow/failure. Prepared checkpoints have private owner/change/generation/record fields with immutable public getters, fallible bounded inventory copies and integer/count/byte preflight. Validation rejects stale/foreign tokens and exhausted generation before host I/O. Exact visible-successor acknowledgement updates generation; durable acknowledgement alone clears dirty. Coordinator preserves committed-owner rejection receipt. Borrowed restoration validates full record and policy before allocation, keeps stored per-actor revision, returns fresh owner/slot generation handles and no authorization bindings.

Independent read-only protocol source review found no custody issue and suggested encoded u32 actor/slot count preflight; these checks were added before token copies. No source fixture, callback, filesystem scenario, compiler, tests, runtime, server or oracle was executed by this worker. Root owns independent fixtures and compile-only evidence. No external implementation or game data imported; the record and persistence policy are original internal designs.
Final M21 world-team and protocol-team read-only owner/restore/token/coordinator reviews found no remaining correction. Read-only root coordinated_checkpoint source review found no sequencing or receipt blocker. Public actors reexports preserve root token/error imports. Owned source and docs frozen; clean restore explicitly reflects validated bytes rather than retroactive directory durability.

## M22 original binding-token intent FIFO

Owned `integration/src/bound_actor_intents.rs`, `integration/tests/bound_actor_intents.rs`, and `docs/M22_BOUND_INTENTS.md`; eight independent queue fixture bodies. Queue retains token/expected revision/structural intent rather than an actor handle and resolves against the supplied registry/live actor owner immediately before every operation. Immutable synchronous binding borrow observes revocation between advances; no concurrent interruption claim. Complete count/step/query arithmetic/credits/result reservation preflight precedes charging. Accepted binding/actor failures spend conservative reservations and consume pending requests, preserving earlier successes; cancel clears pending only. No parsed player identity, UUID, permission or authentication claim; caller registry/actor/world selection and trusted grant policy remain explicit.

Read-only world Bindings production/four fixtures and root original bound-frame admission/two fixtures review found no required correction. World and protocol independently reviewed all eight queue fixture bodies with no required correction. Four binding + eight queue + two frame bodies total fourteen for M22. Queue fixtures cover revocation after enqueue, reconnect, foreign/restored owner, generated collision plus count conservation/revision dependencies, whole preflight rejection, stale reused actor slot, full/cancel/empty and unavailable resident queries. Owned filesystem fixture paths use bounded32 acquisition and only owned cleanup. No fixture callback, filesystem scenario, compiler, test, runtime, server, helper or oracle executed by this worker. Source and docs frozen for parent formatting/compile-only validation; no shared module/Cargo edits.
Parent reports M22 compile-only suite passed with no test execution: 298 authored bodies, 297 Windows and 1 Unix. Root reviewed eight queue fixtures without finding. Final owned docs and source frozen; parent owns publication and its verification.

## M23 timed loopback status runtime source

Owned new `ironleaf-status-host/src/runtime.rs` and `transport.rs`, plus `docs/M23_RUNTIME.md`; root owns configuration, crate exports, main and Cargo. Adapter performs one nonblocking syscall per read/write, pure result mappings expose WouldBlock/Interrupted Pending, read-zero EOF and write-zero existing driver fault policy. Runtime reserves bounded manager/tracking/eight events before bind, checks deadline arithmetic, accepts at most eight attempts per iteration, uses authored bounded manager sweep, absolute five-second admitted lifetime and global run deadline plus one-second grace. Explicit cleanup cancels/retire/drops pending transports; unexpected errors stop listener and best-effort cleanup once per slot, residual invariant owners remain manager Drop. Normal closed owners retire only after output drained. Counters saturate u64 with a flag; returned errors do not expose partial aggregate receipt. Grace processes existing input/output only and admits no new connections.

Read authored manager/driver/stream integration and root config/main source. World source review found config method vs free-function mismatch; corrected runtime to root-owned free limit/status/budget functions as root requested. No external implementation/assets/protocol source imported. No socket was bound, executable launched, callback invoked, filesystem scenario executed, test/compiler/helper/oracle run, credentials accessed or runtime/network query made by this worker. Timings, server acceptance, client interoperability, OS shutdown and resource behaviour remain unproved runtime gates; source fixtures/compile evidence separately owned by protocol/root.
Final M23 read-only fixture review: three root configuration bodies, two protocol synthetic mapping bodies and three protocol scripted status-manager bodies match source contracts with no required correction. Parent reports fmt/check/no-run/clippy and cargo build for status-host passed without executing executable/socket/tests; 306 authored bodies (305 Windows, 1 Unix). Root owns binary size/hash evidence and publication. All owned M23 source/docs frozen.

## M25 pure recovery-decision planner

Owned `integration/src/recovery_plan.rs`, six `integration/tests/recovery_plan.rs` fixture bodies, and `docs/M25_RECOVERY_PLANNER.md`. Explicit borrowed plan/mark/target observations, caller-labelled history/capability/acknowledgements and checked whole observation bytes/count/duplicates preflight precede parsing. Full codec validation and exact raw envelope comparison separate BEFORE/AFTER/conflict; marks must bind the entire exact observed plan bytes. Unknown/unsafe/unreadable states remain explicit, missing target kinds incomplete and unexpected kinds rejected. Actual-count result reservation is fallible; allocation failures propagate rather than asserting malformed bytes. Fixed blocked-reason fields include always-unimplemented filesystem adaptor, reported directory/ack/history gates and unconfirmed record directory receipts. Every decision preserves evidence/dirty owners, blocks normal loading, proposes inspection/fresh preparation and requires adaptor capability. No execute/replay/delete/rollback/load/adoption action or authority.

Six authored bodies cover absent/orphan and every truncated plan/mark prefix, byte identity vs same-generation body conflicts/absence, canonical partial/missing/invalid/unknown target reports, exact/mismatched marks and caller labels/unconfirmed receipts, history/target-set errors, and exact/below observed byte/count policies. Literal original actor envelopes and authored chunk snapshots only. World final read-only six-fixture/docs review found no remaining correction; helper shadowing was corrected to make_plan before freeze. Read-only world codec and root receipt bridge/two-fixture review found no required correction. Validation may temporarily allocate bounded decoded bodies and repeat bounded work; no zero-heap, physical-memory ceiling or CPU/OS deadline claim. No test, compiler, callback, filesystem scenario, socket, status executable, auth provider, helper/oracle or runtime executed by this worker. No host/actor/session inputs consumed or mutated; root owns module export and compile-only validation.
Final independent protocol review of all six M25 planner fixture bodies and contract document found no required correction. World final review likewise found none. Owned source, fixture and documentation files are frozen for parent compile-only validation and publication.

## M26 raw observation review and original gameplay proposal

Owned documentation only: `docs/M26_INTEGRATION_REVIEW.md` and `docs/M26_NEXT_GAMEPLAY.md`. Read-only reviewed frozen storage raw observation source, all five prospective observation fixture bodies, world observation contract, and existing original simulation/session/command queue/point movement seams. No required correction or source blocker. Re-read the final lexical-scope fixture correction retaining an owned capture across observation sessions; foreign-owner rejection and store borrow custody remain consistent. Capture quota reservation precedes metadata while heap raw-buffer reservation precedes reading, explicitly distinct stages. Exact complete raw equality and repeated absence establish observational equality only; failed prefixes remain incomplete. Unsupported durability capability does not implement M25 recovery, issue a transaction, infer acknowledgements, clear dirty owners or grant loading/mutation authority.

Proposed a documentation-only ResidentInteractions owner over WorldSession: checked seven-notice worst-case capacity and neighbor coordinates before any CAS, notices only from its own real changed writes, bounded readonly neighbor observations and original caller-state support proposals, later explicit CAS and preserved stale-conflict semantics. No externally supplied public event can assert a change; no recursive propagation, implicit persistence or vanilla rule claim. World reviewed the proposal without required correction; root reviewed both owned documents as accurate. No source fixture, filesystem scenario, compiler, test, callback, socket, status executable, helper/oracle or external research executed by this worker. Parent owns compile-only validation. Filesystem races, allocation faults, OS I/O scheduling/latency and crash durability remain unproved gates. Owned M26 documents are frozen.

## M27 independent resident interaction fixtures

Owned eight fixture bodies in `integration/tests/resident_interactions.rs` and `docs/M27_SIMULATION_REVIEW.md`. Read-only original interaction production review found no source blocker: complete fanout/coordinates/capacity/staging preflight precedes private session CAS, changed-only fixed-order notices cannot be forged through public ingress, conservative drain credit/result reservation precedes FIFO consumption, and readonly two-query support proposals require later explicit CAS. Constructor and blocked finish retain complete ownership; mutable session access cancels pending notices first. Dirty WorldSession remains subject to its separate finish/checkpoint gates.

Eight bodies cover ordered duplicate notices versus no-op/conflict/unavailable outcomes, fanout/boundary/session caps, partial drain and no refund, Supported/below-minimum Boundary results, unloaded negative neighbors, stale proposal conflicts, generated resident point motion and dirty token invalidation, failed construction/blocked finish custody, cancellation and zero limits. Initial independent world/protocol reviews of all eight bodies found no required correction; additional branch assertions are source-only. Canonical owned temp-child helpers use checked counters, bounded32 acquisition and restricted cleanup. No scenario, compiler, test, callback, filesystem fixture, helper/oracle, runtime or external research executed by this worker. Root owns shared module exports and compile-only validation. Original caller-selected support policy establishes no vanilla semantics, authentication, persistence recovery or release parity.
Final independent world and protocol read-only review confirmed Supported and below-minimum Boundary additions with no required correction. Eight owned fixture bodies and review documentation are frozen for parent compile-only validation.

## M28 original bound block dispatch review

Owned documentation only: `docs/M28_SIMULATION_REVIEW.md`. Read-only reviewed the parent prototype initially staged outside Git/Cargo under task/m28-draft and all eight independently authored protocol fixture bodies. No required correction. Full signed i32 differences are widened before absolute value for original Chebyshev reach. Private binding tokens resolve live grants/actors with exact actor revision before one filtered session step; immutable owner/registry borrows prevent synchronous retargeting. World edits do not advance actor revision. Whole pending count/step/credits/fallible arrays plus M27 conservative fanout/coordinate preflight precede effects; later whole session rejection can follow readonly admission queries without charging accepted-work credits. Accepted invalid/empty dispatch advances only queue step, while nonempty admitted requests share one world step and retain original result indices.

Eight prospective bodies cover revocation/regrant/foreign registry, retired actor/revision failures, ordered CAS conflicts, whole work/fanout/boundary/session preservation, actor availability and large signed reach, revoked support proposals, full/cancel/empty/count policy and mixed revoked/live mapping. Only actual changed CAS publishes notices and dirty world revisions. No actor identity/authentication, no implicit load/save, no automatic support propagation or recovery mutation authority follows. Read-only review only: no compiler, fixture scenario, filesystem body, callback, helper/oracle, executable or runtime executed by this worker. Allocator/private-counter/runtime/parity gates remain. M28 owned review documentation is frozen after M27 publication a021c8cb4be4555ca94529d13ccd671dac279854; parent owns promotion and compile-only validation.

## M29 lead-recorded milestone evidence

Simulation team reviewed exact integer bounds, closed slabs, deterministic ties, full conservative region admission and all eight independent fixture bodies. No required production correction. Lead compile/link/lint passed, source-only evidence. M30 proposal authority/reselection/CAS requirements are original design, not runtime/parity evidence.

## M30 lead-recorded milestone evidence

Simulation team independently reviewed private owner/catalog/policy evidence, whole-hit reselection, widened reach, credit/retry accounting and all eight source fixtures. No required correction; exact3/4 hit and three/six/nine-cell allowance assertions are prospective. Lead compile/link/lint passed; no actor/world/FS/geometry scenario execution.

## M31 lead-recorded milestone evidence

Simulation team implemented private complete inventory candidate guard and two counter/custody bodies; independently reviewed world staged guards, joint wrapper/M30 extraction and eight connected bodies. No production correction. Direct refs/prechecked reports provide no fallible work between commits. Lead compile/link/lint passed, no execution.
