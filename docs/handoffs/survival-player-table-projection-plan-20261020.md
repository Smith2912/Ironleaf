# Borrowed player/table projection plan

Status: UNCOMPILED SOURCE CHECKPOINT for the narrow menu-preview accessor slice.
The design baseline was `42dfa4d51070f0f1d2147d486e7ce371cc1baf84`, following reviewed
`82792b7dcd1992b08109ff57f9c7b3e368a5cd70`, on private non-default branch
`codex/survival-cloud-receipt-20261020`. Integration subsequently allocated only
`survival_transactions.rs`, new `controlled_menu_preview.rs` and this status note.
Compiler allocation remains ZERO. Native codec/controller and durable wiring are
unimplemented; no compilation, tests, lint or formatter was run for this slice.
The integration owner reported zero blockers for82792b7d, verifying remote head,
two-path scope, test hash and original unchanged prefix without rerunning tests.

## Source checkpoint status — not a passing qualification

Original Rust/test source checkpoint:
`28e44b76adb26173164dff56042a679f41cab652`, based exactly on42dfa4d5.
Only the three allocated paths change. Native IDs, wire/container codecs,
controllers, persistence, qualifier paths, clocks and custody owners do not change.
The existing matcher and table boundary/block/reach test are reused.

New public accessors are `ControlledSnapshot::context()`,
`ControlledSnapshot::recipe_preview()` and
`PreparedControlledInventory::recipe_preview()`. The existing owner-level
`controlled_recipe_preview()` delegates to the shared borrowed preview path.
The prepared guard keeps its existing `context()` and consumed-recipe `matched()`;
that consumed report is explicitly not used as the next displayed result.

A private shared helper matches the actual player2x2 or table3x3 input under the
same rules as the earlier live preview. RetainedTable and unreachable/missing
Table return no preview. Prepared table eligibility is captured under the same
owner borrow from the candidate world and reconciled position, not the old world
or a caller-provided context. A prepared harvest removing the table therefore
has no result preview even while its candidate table inputs remain unchanged.
This boolean is projection eligibility only; it grants no mutation/result-take
permission, and all existing prepare authority and commit guards remain intact.
Preview only borrows and returns immutable derived data; it publishes no state.

Five authored tests cover player candidate recipe creation/removal, consumed versus
remaining/exhausted inputs, discard/retry/stale claims, player/table shape
separation with a3x3 wooden pick, retained-table withdrawal without permission,
unreachable current/candidate suppression, and candidate-world table removal.
Fixtures start with empty inventory, acquire the two original logs through the
existing same-owner mining/pickup API, and retain the original wood24 source
(two logs plus the authored table). Expected result quantities, wear and consumed
cells are literal. Typed handback is in-memory only.

Reference-first reread: existing guidance index/manifest and finite facts as above.
An authenticated pinned read of existing `CraftingMenu.java:49..70` returned blob
`7e369923719a91a07dcad4daedcc202c4d4e21c0` (same pin as the table above), reconfirming
server matching/assembly and slot0 result update. No full handler/codecs/imports
were followed. Original Rust retains its own finite matcher; source bodies were
neither persisted nor copied into this implementation or note.

| Source | Bytes | SHA256 | Git blob |
|---|---:|---|---|
| `crates/ironleaf-integration/src/survival_transactions.rs` | 62365 | `97db576f1f840d21e9c541a6a712c48da7cbf1a3a99bd679f222cd2a0f28c27a` | `944cffe05e621926c1208a1ba7ee697064a952e7` |
| `crates/ironleaf-integration/tests/controlled_menu_preview.rs` | 18117 | `3ba67350033a0f251a3ae6981ec583f24e39595e8404c4e1fa269a235758b996` | `7ca2ef90cd17e1fdaba11efe5ce9b645fcbd4bb0` |

Static file/diff inspection and `git diff --cached --check` were performed.
Formatting, compilation, all five new tests, regression suites and lint are
EXPLICITLY UNRUN. No pass from the earlier303 host tests applies to this new
production delta. All borrow/type/behavior hypotheses need allocated validation;
independent review is pending. No denied/uncertain action occurred: compiler work
was not attempted because no slot is allocated. Next step is integration review,
then bounded format/compile/focused tests and affected regressions when allocated.

The design table and proposed interfaces below describe the42dfa4d5 baseline;
its current/candidate context-preview gaps are addressed in source by this narrow
checkpoint, pending compilation/review. All broader native/binding/output/durable
gaps remain open. This is not native menu activation or a deployment checkpoint.

## Reference checked first and evidence boundary

Read the existing reference index and manifest from guidance
`a64776d7e8f4728d1198a2a8e3000746be4b1ebe` and the committed original facts packet
`native-menu-finite-facts-70d65961-20261020.json` (13734 bytes; SHA256
`d4eb27f2a8243a1ea43277ab58f400c93d0709736bb166acf027a83f1210bd69`).
Reference is Minecraft26.3/protocol777/world5023/Java25 at private
`Smith2912/minecraft-server-reference`, pinned commit
`70d6596173e53d4191e0b815ccc6f1af45bda098`, prefix `reference/26.3/src/`.

Authenticated pinned-file reads succeeded for the following existing spans:

| File under source prefix | Lines | Returned Git blob | Retained raw SHA256 from prior finite packet |
|---|---|---|---|
| `net/minecraft/world/inventory/InventoryMenu.java` |20..34|`9d0501f3b85e4e3fe982a50ada3370638d389fb3`|`1985b0ee4d4a01fdea9f3bb13c5ec4c22adcd33a7cfe97254c1019a9cd814520`|
| `net/minecraft/world/inventory/CraftingMenu.java` |21..35|`7e369923719a91a07dcad4daedcc202c4d4e21c0`|`28eb57129344b4672b2967424df97d4514f1802dca24c779a824a368db367294`|

Returned blob identities match the finite packet. Only those spans were newly
projected; raw full-file SHA256 values are inherited evidence, not newly computed
from partial responses. The spans reconfirm player/table role ranges below.
Remaining recipe, content, cursor and open-screen facts reuse the prior six-file
finite study and retain its limits. No imports/dependencies were followed, no new
mining audit, clone, decompilation, source-body persistence or runtime occurred.
The plan contains original facts/design only; preserve existing licenses,
notices and exposure records. This is no clean-room/legal-clearance claim.

## Existing components to retain

| Existing source | Actual available contract | Limit for this plan |
|---|---|---|
| `ironleaf-host/src/slice.rs` | Same-owner snapshot, request, recipe-preview and prepare forwards | No native menu controller or table projection is activated |
| `ironleaf-integration/src/survival_transactions.rs:180` | `ControlledSnapshot` borrows actual inventory, menu/cursor, table, world, ground and complete config | No snapshot menu-context or derived-result accessor |
| Same file:255 | `PreparedControlledInventory` exposes candidate inventory/cursor/table/context, resource snapshot, block event, ground and reconciled motion | No accessor for next candidate-grid result; `matched()` is the consumed recipe report |
| Same file:759 | `controlled_recipe_preview()` derives from current input/context/reach; retained table has no result permission | Current live preview cannot stand in for the next grid while a mutable prepared guard is held |
| `ironleaf-host/src/survival_projection.rs:175` | Player41-custody to46-menu-slot projection, caller-bound item/state conversion | Derived result remains empty; no table content/nonzero container codec |
| `ironleaf-sim/src/inventory.rs:367` | Existing player menu/backing conversion; semantic table custody remains separate | Do not reuse player slot45 conversion for a table |
| `ironleaf-host/src/gameplay_slice.rs:1130` | Existing staged inventory output/history-before-commit pattern | This path does not call the controlled survival transaction API |
| Same file:761 | Private `install` assumes empty queue and a preflighted bounded plan | Reuse these invariants; do not expose it as an unrestricted new queue |
| `ironleaf-host/src/resource_gameplay.rs:327` | Existing block/entity/inventory/motion planning components | Reuse components under their owner; not proof of a composed controlled-menu transaction |

Clarification of the older validation note: player projection already includes
2x2 input slots through `player_custody_menu_index(36..39) ->1..4`. It is inaccurate
to say that all player crafting-grid cells are left empty. Missing pieces are the
derived result and distinct table view/routing. This document corrects that
phrase without changing the reviewed historical receipt.

## Proposed borrowing interfaces

Names here are design placeholders, not claims of exported/compiled Rust APIs.
The smallest production extension should be selected and reviewed by integration
before editing any module.

1. **Owner-produced current view.** Introduce a narrow borrowed menu view from the
   same controlled owner. It holds immutable references to inventory41, cursor,
   table9, config and a checked context/result descriptor. Add a checked context
   accessor to the existing snapshot, or construct this view inside the owner;
   a caller-supplied Player/Table enum must not grant table permission. Derive
   result from the existing matcher and the existing reach/context policy. Reuse
   `controlled_context()` internally rather than introducing another authority.
2. **Prepared candidate view.** Borrow from one `PreparedControlledInventory`
   through encoding and output admission. Derive the next result from the
   candidate inventory/table and the same recipe/context policy. A narrow owner
   accessor can share the existing pure preview logic. Do not call the current
   host preview while the guard holds its mutable borrow, clone/restore an owner,
   or use `matched().output` as the next display: a take can exhaust a recipe,
   while a grid edit can create a result without any consumed-recipe report.
3. **Distinct semantic role views.** An enum distinguishes PlayerView and
   TableView. Both borrow custody; neither owns an authoritative result stack.
   A result display may copy an immutable Stack value for encoding, but that
   value is not added to resource totals, saved, transferred or taken directly.
   Projection is pure/fallible and cannot advance requests, sequences or clocks.
4. **Connection-owned verified binding.** A separate descriptor ties connection
   identity, current container lifecycle, menu kind and published state to the
   existing authority/replay owner. Native packet/menu IDs, item/component codecs
   and container encoding come only from independently verified evidence. A
   client number or matching layout cannot construct a verified binding. The
   descriptor stores protocol publication metadata, not inventory or a second
   crafting/mining/custody kernel.
5. **Borrowed output plan.** Build an encoded, bounded complete plan while the
   prepared candidate remains alive. Its admitted publication token owns only
   reserved output/history capacity. Commit consumes the original guard exactly
   once, then publishes already admitted bytes and protocol metadata through an
   infallible reserved path. If such a token cannot be supported by the existing
   transport, stop and request that owner's minimal interface extension.

Current/pending result derivation and menu context need narrow integration-owner
extensions. Variable-container content/OpenScreen/input codecs need the wire
owner. This plan requests none of those edits under the current allocation.

## Distinct roles and proposed routing

Ranges are inclusive. Both studied menus have46 positions but different roles;
there is no native50-slot inventory obtained by concatenating logical custody.

| Role | Player | Table | Routing rule |
|---|---|---|---|
| Result |0|0|Derived display; take calls existing controlled recipe transaction |
| Grid |1..4|1..9|Player2x2 borrows inventory36..39; table3x3 borrows table9 cells |
| Armor |5..8|Absent|Player armor is unsupported by this41-slot model; empty/refuse writes |
| Main storage |9..35|10..36|Borrow existing storage; qualify exact table backing order before activation |
| Hotbar |36..44|37..45|Reuse selected-slot authority; table backing order requires evidence |
| Offhand |45|Absent|Player maps to logical40; table must not serialize offhand |
| Cursor |Separate|Separate|Never append it to the slot list or treat predictions as custody |

**Table45 is the final hotbar position, not offhand.** Player slot45 maps to
logical40; applying that conversion in a table is an error. A future table route
must not hide or destroy the separately retained offhand just because it has no
table wire slot. Offhand swaps, if supported, need their own verified action
contract rather than an invented table slot.

The prior finite study did not follow the standard inventory helper; do not claim
its backing order is newly proved by these role ranges. Player's existing backing
mapping is an Ironleaf contract already in code; table mapping still needs a
bounded read of the existing helper. Result takes, unsupported armor/actions,
outside-slot sentinels and close require typed actions, not array-index fallback.

On OpenTable, use the existing close/input-return transaction and capacity refusal
before changing context. RetainedTable after typed restoration holds actual
inputs but grants no result/reopen permission. Recovery must obey the existing
withdrawal/close policy; projection must not manufacture permission from custody.

## Binding gaps that block native activation

- Numeric crafting-menu registry ID and OpenScreen packet ID are unproved by the
  finite packet. Never infer registry IDs from declaration order.
- Container-ID primitive representation, title component codec, input enum values,
  HashedStack details, actual native item/block bindings and table backing order
  need exact retained evidence. The prior click declaration's changed-map cap128
  is a source fact, not a complete parser/handler qualification.
- Existing `gameplay_inventory::ContainerContent` has fixed46 slots and no
  container-ID field; its encoder writes container0. A distinct container-aware
  envelope/codec is necessary. Reusing its current encoder for a table would send
  the wrong identity even though both layouts have46 positions.
- Server content uses authoritative optional ItemStacks plus separate cursor;
  click predictions use hashes. Exact prediction validation/resync behavior and
  native primitive details require their own bounded evidence and wire review.
- StateId/publication history and semantic actor/menu/resource revisions have
  different roles. Preserve overflow/stale refusal and existing replay history;
  do not use a client stateId to replace a `ControlledRequest` or reset history.

No native numeric values or additional source study beyond the two recorded
spans are claimed by this plan. Bindings remain disabled until those gaps close.

## Complete output reservation and failure order

1. Under the existing transport's input/frame/envelope budgets, parse and bind the
   request to the active connection/container/menu lifecycle. Reject malformed,
   future/unknown or unsupported claims according to the existing owner's policy.
2. Obtain a fresh owner request and one prepared transaction. Capture candidate
   result/context from that guard and stage protocol state/history separately.
   Preserve the same original mining tracker and prepared control guards.
3. Encode every required output: menu result/grid/storage/cursor, open/close
   response when applicable, block event, ground-item spawn/update/despawn,
   tool wear/selected state, any reconciled motion/correction and mining ACK.
   Plan only actually required effects but never omit one to fit a quota.
4. Reserve the complete packet count, encoded bytes, outbox space, correction/
   outstanding-ACK capacity, visible-entity IDs and replay/publication history.
   Bound staging and counters before mutation. Neither encoding nor allocation
   may remain fallible after the model commit. A bundle is not a substitute for
   server-side atomic admission and makes no claim of atomic client receipt.
5. On any failure, drop all prepared guards, candidate view and reservations.
   Do not consume items, tool wear, sequence/ACK, resource/material credit, clock,
   context revision, published state/history or entity IDs. Existing input charges
   already spent for a received frame remain spent; this is not a budget refund.
   Authoritative resync also needs its own bounded output admission.
6. Once all admission succeeds, consume the one guard and publish the reserved
   bytes/state/history exactly once. Repeated/stale/result clicks must pass the
   existing replay policy rather than mint another prepared output from a stale
   client snapshot. A socket failure after commit retains committed custody and
   queued-output progress; it must not roll back only the world or only inventory.

No new scheduler, mining implementation or correction clock is part of this plan.
Table opening must not bypass correction/loading/authentication gates maintained
by the existing connection owner.

## Refusal/replay regression matrix for future allocations

These tests are proposed unless explicitly marked existing below. Expected wire
roles/counts/material budgets must be literal independent assertions. No grants,
ignored failures, native-ID guesses or replay resets to obtain green.

| Area | Required cases | Invariant / oracle |
|---|---|---|
| Pure roles | Every player/table role; endpoints0,4/9,35/36,44/45; unsupported armor/outside values | Literal menu-specific positions; table45 never offhand; cursor separate; no50-slot output |
| Binding | Wrong connection, wrong container, Player/Table mismatch, reused/closed ID, missing native bindings | No encoding/send authority, custody or revision change; no guessed fallback |
| Candidate result | Grid edit creates/removes recipe; take exhausts inputs; quantity leaves another recipe; invalid pattern | Preview follows post-candidate grid, not `matched()` or prior display; result not owned twice |
| Recipe forms |2x2/3x3, valid offset/shift, mismatch, tool wear, full cursor, partial/full storage | Exact input consumption/output count/material/tool budget; unsupported forms refuse |
| Atomic output | Fail each required encoding/reservation; aggregate bytes/packet/history/entity/correction quota | All candidate effects discarded; independent complete state + sequence/history equality |
| Retry/replay | Same request after discarded output, duplicate result after commit, stale/future state, full-cycle inventory replay | First successful commit once; same candidate retry after discard; no duplicate output/credit |
| Menu lifecycle | Open/close failure, partial table inputs, cursor held, offhand retained, unreachable/missing table, retained-table restore | No lost custody or new result permission; no half-published container transition |
| Inputs | Malformed hash/map/enum, declared-cap edges127/128/129, oversized payload; partial/coalesced frames | Strict finite parsing; predictions never replace owned stacks; existing frame charges/gates |
| Transport | Queue full, partial delivery, failure after some bytes, disconnect with pending outputs | Precommit failure unchanged; postcommit failure retains complete committed state and output progress |
| Restore | Nonempty cursor/grid + save refusal, durable reload, stale old connection/menu claims | C5-owned serialization and write transaction; all custody exact, old authority invalid |
| Client | Authenticated26.3 earned wood/craft/mine/pickup/build/reconnect | Separate integration/client approval; no test-only item grants or live-save reset |

Cap-edge tests refer only to the retained declaration. Exact acceptance/error and
resync expectations must be completed by the wire/controller owner after codec
and handler facts are qualified; this table is not a native handler specification.

## What is tested and what remains unimplemented

Existing evidence at82792b7d/source85db565c: eight focused tests passed; host303
passed,0failed,1existing ignored; strict clippy/fmt/diff passed. The original four
and helpers remain unchanged. Follow-up covers twelve direct semantic placement
cases (six faces/both hands, supported negative chunk-edge targets), real C1
inventory-output quota discard/retry, earned capacity/result/close refusal,
nonempty IN-MEMORY typed handback, stale requests and cancellation/replay.
Those results are inherited; this documentation allocation reran no checks.

Not tested/implemented here: distinct native table codec/OpenScreen, candidate
result view, verified native menu routing, complete combined output reservation,
real framed controlled-menu transactions, C5 durable serialization/reconnect,
cross-chunk placement, or actual client acceptance. Prior real-client movement/
mining failure is not superseded. Reference source observations are not runtime
qualification. ROOT retains Railway, live saves, release and deployment custody.

Suggested sequencing: integration chooses narrow owner/view API and allocation;
wire owner closes binding gaps using the existing retained reference; implement
pure role projection with literal tests; connection owner composes output/replay
admission; C5 provides durable integration; independent review and separately
allocated client gates follow. No production authorization is granted by this plan.
