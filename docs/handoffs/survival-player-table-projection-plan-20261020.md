# Borrowed player/table projection plan

Status: BOUNDED PREVIEW COMPONENT CHECKS PASSED; successor independent review
pending. Reviewed source `cec9970a77060a6c2d1c8503c69da5cf1b7b6323` has formatting-only
Rust successor `e92efc38f63e31a652bf22a4bf4d04c55a94f979`. The allocated three paths
remain the only changed paths. Native codec/controller/durable wiring remain
unimplemented. Compiler allocation returns to ZERO at this handoff.

The integration owner reported zero blockers for82792b7d, verifying remote head,
two-path scope, test hash and original unchanged prefix without rerunning tests.

## Current preview-component validation receipt

Integration reported independent source review0blockers on exactcec9970a; that
review did not run checks. Under the subsequent one-slot allocation, all requested
checks below reached terminal exit0. No semantic failure or fix occurred.
Both Rust files equal the exact output of installed rustfmt edition2024 applied
to the reviewedcec9970a bytes (`09-format-equivalence.json`). The same two source
SHA256 values remained constant across debug/release, regression, lint and check
bookends. New immutable formatted source successor is
`e92efc38f63e31a652bf22a4bf4d04c55a94f979`.

| Rust file | SHA256 | Git blob |
|---|---|---|
| `survival_transactions.rs` |`5540efc0c443587521be3d52b0b5235e61a41ab45530cc8c6329e7c8e8a62116`|`58fddd2663a6dabc91d78edbcfbecbe9bd2df5a5`|
| `controlled_menu_preview.rs` |`4e85fb9461fa8ccb596173372888b8fa6bad15d2f57019c0075d11130b28cb79`|`7ddbeca646d299078494a76e2c837e97da80f2c0`|

Results: five focused tests pass in debug AND release; integration suite453 passed,
0failed,0ignored; host suite303 passed,0failed,1pre-existing ignored. The focused
five are included in the integration suite, not extra distinct tests. The ignored
host test is the separately gated bounded60-second diagnostic qualification.
Strict all-target clippy and check covered both ironleaf-integration and
ironleaf-host. Clippy used `-- -D warnings`; check used per-command
`RUSTFLAGS=-D warnings`. Final scoped fmt and diff checks passed.
No failed check output exists for this milestone; all raw outputs are preserved.

All Cargo commands used `--locked --offline -j1`; tests used
`-- --test-threads=1`; release additionally used `--release`. Each check had a
1200-second timeout and ran sequentially. Explicit existing Rust/Cargo1.99.0
binaries came from
`/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/`.
Per-command selection: `RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu`,
`RUSTUP_AUTO_INSTALL=0`, explicit CARGO/RUSTC/RUSTDOC, selected bin first in PATH.
Verified binary paths/lengths/hashes are retained in `00-custody.json`.
Cache: `/workspace/tooling/cargo`; owned reused target:
`/workspace/c3d-validation-20261020/target`; owned temp/receipts:
`/workspace/c3d-menu-preview-validation-20261020/`.
No install, fetch, component update, settings change or toolchain rollback occurred.

| Check | Real PID | Exit | Seconds |
|---|---:|---:|---:|
| `01-format` | 7394 | 0 | 0.064 |
| `02-focused-debug` | 7396 | 0 | 2.68 |
| `03-focused-release` | 7715 | 0 | 12.548 |
| `04-integration-regressions` | 7877 | 0 | 30.476 |
| `05-host-regressions` | 13951 | 0 | 51.949 |
| `06-strict-clippy` | 16880 | 0 | 12.531 |
| `07-strict-check` | 17182 | 0 | 15.901 |
| `08-final-fmt` | 17619 | 0 | 0.064 |

The initial authored-source comment in the test file and initial unrun statuses
below describe creation atcec9970a. These current receipts supersede those statuses;
no earlier303-test pass was substituted for the actual regression run on this delta.
All owned check processes are stopped, and the allocated ONE Rust slot is
explicitly released. The final push/release receipt will bind the final note head.

These checks qualify the original Rust preview component only. Native table
backing order, container/codec/numeric bindings, composed output reservation,
controller activation, C5 durability and real client acceptance are still absent.
No reference/Java/game runtime, qualifier-path edit, merge, deployment or live-save
access occurred. Independent review of the final successor remains required.

Raw receipt manifest: `/workspace/c3d-menu-preview-validation-20261020/raw-receipt-manifest.json`,
3693 bytes, SHA256 `ec44bbb671a4787b69ecbba34004e72822845e1bb5aaf9992073b1ecd3d4b8cc`.
Individual source-bookend/process/output receipt hashes:

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `00-custody.json` | 1764 | `bc79dc4249ccf4684373e0197869c01a450384556b25ed31999ae83a2573069d` |
| `01-format.json` | 961 | `f70829669f2e9c6d9347ccae7f0c17d93b9e454e474197b17e6bab6c5b9381d2` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-focused-debug.json` | 970 | `f97ca09a7286af7e251bed26f87155557ad4d1dff068ef6e3eeecc4b615ac878` |
| `02-focused-debug.log` | 849 | `3c4852e9423aadf4eef14dde7f2865338abaa12cf6289dee1efbe71b9b6a5adf` |
| `03-focused-release.json` | 989 | `9b12379693f332776c05ecfec6c44f276f23501699e4890fe56c34142697478f` |
| `03-focused-release.log` | 1469 | `e0814782b123e34211100b160bf522e3308dfd58b6420ce6bafd9d0cd9e587b7` |
| `04-integration-regressions.json` | 927 | `8c2b74b6f45e2c19f2c992e41e13494e2d8cd2dfbfe4ea1e9bc0654da6b4d5f5` |
| `04-integration-regressions.log` | 55839 | `f18a519d3176c8ada54e409cb296e5aec8944b3b9c324563e0256aea0f3a16ec` |
| `05-host-regressions.json` | 921 | `5378917c4c838af9fd35f5ac46a9af020dbead6ef0913ceb2421eeae34004925` |
| `05-host-regressions.log` | 41343 | `999dc62bd48b7e40396daf8ba43f74a4d67d7c994671a16df309b50ec53171f4` |
| `06-strict-clippy.json` | 984 | `4c8ecd8c0d6df8905c3da93038372243d71862da1c43ab1e50ad5bc077f48a85` |
| `06-strict-clippy.log` | 259 | `526db115ba509ef4ba4b64cc2e7e00b5a0d497de7c84419843f9810a867c0d75` |
| `07-strict-check.json` | 947 | `1437955fbddb80d2096bb667df8b9e4b14fc6f7d4b8f8e6ca8638b1e49efb601` |
| `07-strict-check.log` | 973 | `db53529f2cedf758d6da5844017b32eb368d6b921b6c67bedb1f021cd2307c58` |
| `08-final-fmt.json` | 977 | `ee497bd3e2328afa79154c7f7a4c1a18ac352a02cd99801d6aff069b9fc29741` |
| `08-final-fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `09-format-equivalence.json` | 559 | `ea568536e73180baefb808d89c3346d0e60a2713d6e6347fc41fdb758309791a` |
| `10-integration-counts.json` | 74 | `90637e1455597995ee7d197dfc68f1141a97f9492e924ab7a59535e7970555e8` |
| `11-final-validation.json` | 671 | `054240af0a6f5b0cdebb4345071b7928da17a6bae472ac411cdaf83fa23fc4b6` |
| `12-diff-check.json` | 31 | `36ac9792d3cfad075c1abe4af160c641cce0f80491e4bd2e56176885914af1f5` |
| `12-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `run_check.py` | 1824 | `9440cc0b74a4e44ecfd81c646d75f0c936c3a82e0f897dd4410bcb28611833a7` |

## Initial source checkpoint status — historical, superseded by validation above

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
Those results were inherited by the initial source-only plan allocation. The
later allocated preview-component checks are recorded in the current validation
section above; no earlier result alone validates the production accessor delta.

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
