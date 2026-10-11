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
