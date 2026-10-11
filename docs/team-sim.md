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
