# Controlled-chunk inventory: reuse audit and next contract

Audit date: 2026-10-19. This document describes the original source in the
`fix/play-action-custody-20261019` working branch. It proposes no runtime change,
new item authority, merge or deployment.

**Audit completion: PASS. Real inventory rearrangement: UNFINISHED.** The live
playtest supports starter-item placement with a real debit, selected-hotbar
notifications and authoritative inventory corrections. A click currently produces
an explicit refusal and correction. It does not pick up, move, split, merge,
swap, craft or drop a stack. Successful parsing or a corrected screen is not a
successful inventory transaction.

## Existing original implementation and actual wiring

| Existing source | Implemented behavior | Connection to the live controlled chunk |
| --- | --- | --- |
| `crates/ironleaf-sim/src/inventory.rs`, `Inventory::transfer` | Moves a positive count between two distinct slots. Validates source count, item equality for merging, destination count capacity and integer arithmetic before publishing either slot. Success conserves the transferred item; errors change neither slot. | Reusable model primitive. It has no cursor, click mode, actor identity, menu mapping or packet authority. Different-item swap is not implemented by this operation. |
| `crates/ironleaf-integration/src/actors.rs`, `Actors::transfer_actor` | Checks the actor handle and expected actor revision, reserves the next actor/change revisions, calls the model transfer, then publishes revisions and dirty state. | Already connected to original host-side APIs below. It mutates immediately on success; it is not an outbound-packet transaction guard. Calling it before fallible encoding would be unsafe integration. |
| `crates/ironleaf-integration/src/playable_owner.rs`, `PlayableOwner::transfer` | Applies owner mutability/frozen/generation checks and delegates to `transfer_actor`. | An existing alternate original owner API, not the `FractionalSurvival` owner used by Railway. Switching owners would require reconciling world, movement and lifecycle contracts. |
| `actor_intents.rs`, `body_actor_intents.rs`, `bound_actor_intents.rs` in the integration crate | Existing original intent paths dispatch revisioned transfers. The bound path retains a token until dispatch-time binding resolution. | Evidence that transfer plumbing already exists elsewhere. These queues do not implement the Java menu/cursor contract and are not a reason to bypass the live authenticated-session owner. |
| `crates/ironleaf-integration/src/actors.rs`, `Actors::prepare_debit` / `PreparedActorDebit` | Checks exact expected stack, actor revision, item/count and bounded staging; creates a private inventory candidate. Dropping the guard preserves state. Commit replaces the inventory and publishes revisions/dirty state without a fallible lookup or callback. | The correct reusable staging pattern. `FractionalSurvival::place` already combines this guard with a staged world edit. There is no corresponding prepared transfer/swap/menu guard yet. |
| `crates/ironleaf-integration/src/survival_slice.rs`, `initialize_survival_slice`; `fractional_survival.rs`, `FractionalSurvival::new` | Deliberately creates and requires exactly one slot, eight starter items and maximum stack count eight. Resident actor limits also allow only one inventory slot. | Active controlled-chunk model. `place` reads and debits slot0; `break_block` creates no drops. End-of-session handback preserves only the world editor and discards session actor/inventory state. |
| `crates/ironleaf-host/src/slice.rs`, `OperatorIntent` / `SliceHost::handle` | Dispatches only Move, Place and Break to the fractional owner. | No public live transfer intent exists. There is no already-authorized transfer call merely waiting to be connected here. |
| `crates/ironleaf-host/src/gameplay_slice.rs`, `count`, `snapshot`, `slot`, placement and trusted click route | Requires the one-slot model, projects internal slot0 onto menu slot36, leaves the other45 menu slots empty and selected hotbar index0 initially. Placement debits the model and updates the relevant output slot. Complete parsed clicks are refused with a full authoritative snapshot and fresh server inventory state ID. | Active runtime bridge. Selecting another hotbar position does not move the starter stack there. Current placement accepts only selected index0; adapting only packet dispatch would leave the model inconsistent. |
| `crates/ironleaf-java/src/gameplay_inventory.rs` | Encodes/decodes the fixed46-slot content and slot updates, narrow bound item/count policy and an always-empty carried stack. | Existing menu output codec needs explicit carried-stack support for real pickup. It currently cannot represent a nonempty cursor. |
| `crates/ironleaf-java/src/play_inventory_request.rs` | Fully parses a bounded menu0 click, including untrusted changed-slot/carried predictions and component hashes. Returns state ID, target slot, button, mode and changed-slot count. | Active refusal decoder. It deliberately discards stack predictions. They cannot authorize item creation or substitute for server state. Execution needs a validated semantic intent derived from current authoritative state. |

Existing evidence is reusable without reimplementing these primitives:

- `crates/ironleaf-integration/tests/actors.rs` includes
  `revisioned_inventory_transfer_conserves_counts_and_failures_preserve_authoritative_state`,
  handle retirement/reuse and foreign-handle refusal.
- `crates/ironleaf-integration/src/actors.rs` contains prepared-debit tests for
  staging limits, revision overflow, dropping a guard and explicit commit.
- Placement integration tests exercise stale actor revisions after transfers,
  establishing why an inventory revision change must remain visible to a pending
  block action.
- `crates/ironleaf-host/tests/playtest_interactions.rs` verifies that click claims
  do not mint items, full corrections restore the model, malformed payloads do not
  consume model input and snapshot encoding failure at state-ID VarInt growth is
  transactional. These are refusal tests, not successful rearrangement evidence.

This audit used repository source and existing tests only. No external server
implementation, game execution, reference code, registry dataset or new test run
was needed. Other workers own current runtime changes and qualification.

## Smallest coherent next milestone

The proposed milestone is real pickup, right-button split/single placement,
same-item merge and hotbar swap within the player's storage and cursor, using only
the existing starter item and at most eight owned items in total. It changes the
current one-slot authority contract and therefore remains a specific scope and
acceptance decision before implementation. It adds no item source, crafting,
armor, offhand, container blocks, dropped entities, combat or persistence.

Decide storage/cursor custody explicitly. Recommended: one inventory owner with
36 storage slots plus one private cursor slot, so ordinary transfers and cursor
moves share one candidate and actor revision. Preserve original starter slot0.
A proposed internal mapping is:

| Internal ownership | Proposed menu projection | Admission rule |
| --- | --- | --- |
| Storage0..8 | Menu36..44; selected index maps to storage0..8 | Hotbar, with starter eight in storage0 initially. |
| Storage9..35 | Menu9..35 | Ordinary storage. |
| Private cursor36 | Content packet carried stack; no addressable menu slot | Only server-computed pickup/place transactions may change it. |
| No owned storage | Menu0..8 and45 | Keep empty and refuse interactions; crafting/output/armor/offhand require separate rules. |

This is an explicit proposed mapping, not new evidence about the pinned client's
menu rendering. Verify it against the retained Java26.3 menu-layout facts before
shipping it; the current bridge only establishes its menu36 mapping. Every
accepted index must pass one mapping function. Never cast an arbitrary signed
menu slot or outside-click sentinel into a model index.

Alternative: keep a36-slot `Inventory` and store the cursor separately in the
same owner. This requires a prepared transaction that holds both states and
commits them atomically, including revision, teardown and serialization rules.
A cursor in `GameplaySlice` with independently committed actor storage is not an
acceptable shortcut. A full46-slot model is another option, but reserved menu
positions must remain inaccessible and it still needs explicit cursor custody.

The per-stack bound can stay eight. Increasing storage capacity must not turn
that into permission to initialize36 independent eight-item stacks. For each
rearrangement, the sum of counts per item over storage plus cursor must be equal
before and after. Placement still debits exactly one existing selected item;
breaking still creates no inventory item. The already approved ground movement,
authentication, interaction reach and Railway60 quotas remain unchanged.

## Concrete code changes for that milestone

1. Add a bounded private inventory plan in `actors.rs`, modeled on
   `PreparedActorDebit`: validate handle, expected actor revision and exact
   expected source/destination/cursor stacks; stage an owned candidate of at
   most37 slots; reserve next actor and aggregate change revisions. Run existing
   `Inventory::transfer` against the candidate for moves, splits and merges.
   Add an explicit two-slot staged swap primitive for incompatible stacks;
   `Inventory::transfer` correctly refuses that case. No live two-step
   `set_slot` sequence may expose a half swap or create a failure after one write.
2. Generalize `survival_slice.rs` and `FractionalSurvival::new` to the exact new
   initialized shape and limits. Add a narrow trusted inventory operation through
   `FractionalSurvival` and `SliceHost`, retaining the authenticated actor owner;
   do not expose mutable `Actors` as a network convenience. Count each admitted
   transaction against the existing action/input allowances with a documented
   single charge. Allocation or revision exhaustion must fail unchanged.
3. Generalize `GameplaySlice` counting/projection and placement to the mapped
   selected hotbar source. Placement preencodes its selected-slot correction and
   stages the debit from that exact source. Preserve item identity, count,
   actor/world revisions, body/reach checks and existing block-action custody.
   A menu transaction that changes the actor revision must cause a stale pending
   break to be refused or explicitly invalidated; do not rebase it silently.
4. Extend `ContainerContent` and the output codec with a bounded real carried
   stack, shared item/count validation and exact output-size preflight. Keep all
   reserved slots empty. The decoder's untrusted prediction hashes remain
   non-authoritative. Convert only validated menu0 slot/button/mode fields into a
   semantic intent, using pinned26.3 mode facts rather than another release's
   packet layout. Retain full parsing, byte caps and malformed-input refusal.
5. Compute each candidate result from current server storage/cursor, selected
   slot and exact revisions. Compare a request's state ID with the current server
   inventory state: stale/ahead requests produce a correction, never a guessed
   transaction or client-selected version. State IDs are server-owned monotonic
   checked values, distinct from actor and world revisions. No wrap/reset bypass.
6. Before committing, encode the complete resulting content/cursor correction
   and reserve the existing fixed outbox and work budget. Expose a read-only
   candidate preview on the prepared guard for this purpose. Only after every
   allocation, byte/packet bound, sequence/state check and quota preflight passes
   may one infallible commit publish actor inventory/revisions, cursor, server
   inventory state, quota charge and the owned output plan. Dropping the plan or
   a failed encoder must change none of them. An exclusive prepared guard retains
   custody; a detached candidate instead needs exact compare-and-swap checks
   against the captured handle/generation, revision and stacks at commit.
7. Keep output custody separate from delivery. Queuing a correction is not peer
   receipt. Existing backpressure must block another transaction until output
   ownership is safely transferred; disconnect must retire the same owned
   session state, never replay or mint the client-predicted cursor.

`Actors::transfer_actor` remains useful for trusted immediate operations and as
an implementation reference. Its existing immediate-success semantics cannot
replace step6. Likewise, `Inventory::set_slot` is initialization/replacement
machinery, not a rule granting claimed items.

## Close, cursor and disconnect rules to decide

For closing menu0 while holding an item, propose a deterministic staged return
from cursor into existing matching storage stacks, then the first available
storage slot, preserving the total and existing count cap. Preencode the resulting
full snapshot. If the return cannot be planned, refuse the close transition and
correct from unchanged state; do not drop an entity, delete the cursor or invent
capacity. With only eight total items and36 storage slots, return capacity should
be available, but the implementation must validate that invariant.

For connection termination, retain the current disposable-session policy: the
entire actor inventory, including any new cursor, is retired together; only the
world editor survives. Do not add inventory persistence, item return on rejoin,
a dropped-item entity or an isolated cursor save as an accidental side effect.
Any later persistence milestone must include storage and cursor in the same
checkpoint and define recovery. Reconnect starts under the existing starter
policy; it is not proof that a previous correction was received.

For outside-click slot-999, refuse and resync until a real drop/lifecycle model is
approved. Container IDs other than the admitted default menu remain refused.

## Staged modes and completion evidence

| Stage | Real operation required before calling it working | Required tests and bounds |
| --- | --- | --- |
| A: pickup and return | Left pickup from storage to cursor; left placement/merge from cursor; right pickup split and right placement of one, all server-computed. Pin the exact rounding/button rules before implementation. | Empty source/cursor, odd split, exact capacity, depleted source, same item and incompatible target, all storage boundaries, reserved positions, cursor serialization and item-total conservation. |
| B: hotbar swap | Server-computed swap between valid storage and selected hotbar slot; incompatible stacks need a staged two-slot swap. Keep selected-slot identity distinct from where items reside. | Same-slot behavior, empty/full endpoints, different-item refusal until that item is admitted, stale state/revision and selection followed by placement from the new exact source. |
| C: quick move | Deterministic bounded destination order between the explicitly admitted storage regions, merge then empty slot as specified; one atomic candidate across every destination. | Partial fills, no capacity, exact scan cap36, no double charge, no partial live mutation on a late failure. This is not authorized by merely enabling Stage A. |
| D: drag | Explicit bounded start/add/end drag state owned by the same actor and menu state; distribute only an authoritative cursor count. | Duplicate target, reserved target, invalid phase, stale state, timeout, interruption by place/move/close/disconnect, bounded36-target set and conservation. Never infer a drag from independent clicks. |

Crafting, creative clone, collect-all/double-click, throw/drop entities, offhand,
armor and nondefault menus stay explicitly refused until their own rules and
milestones exist. Parsing their mode enumeration is not functional support.

Later scoped milestones are recorded in INVENTORY_SLOT_CUSTODY_MILESTONE.md,
HAND_SWAP_CONTROLLED_MILESTONE.md and COLLECT_TO_CURSOR_MILESTONE.md. Those add
owned crafting-input/offhand custody, F-key swapping and bounded collection;
recipes, armor, creative modes, arbitrary menus and item-use effects remain
unfinished. Their simulated evidence is separate from client acceptance.
The later VOLUNTARY_DROP_CUSTODY_MILESTONE.md adds paired owned-slot/cursor
extraction and stationary ground admission, replacing the earlier outside-click
refusal only in the explicit tool/resource mode. Throw physics remains unfinished.

The integration acceptance suite must pass the entire configuration/loading/Play
flow, select/pickup/split/merge/swap/place/close sequence and server-output decode,
with every request fragmented and with coalesced requests. Include malicious
claimed items/hashes/counts, stale and ahead state IDs, retired/foreign handles,
actor/world revision changes, state/revision overflow, output-capacity growth,
outbox backpressure, allocation/work-quota failures, and disconnect at every
prepared/committed/output-custody boundary. For each rejection assert unchanged
model, cursor, world, revisions, input/action charge and output ownership except
for an explicitly planned authoritative refusal correction. Inventory-only
transactions must not edit the world. Do not replace a failing interaction with a
successful no-op assertion.

**Next action:** approve the finite storage/cursor and Stage A/B contract, confirm
the pinned menu/button facts, then implement the staged transaction and adapter
using these existing primitives. This document completes the reuse audit; it does
not claim real rearrangement or actual-client acceptance.
