# Original joint item and world placement

M31 narrows M30 placement to a positive trusted item cost and an actual changed
world write. `ItemPlacementIntent` carries the existing token/revision/delta and
an inventory slot. The trusted `ItemPlacementPolicy` separately selects item,
positive count, existing placement policy and independent inventory/world staging
caps, each at most 4096. Intent does not supply registry, replacement, reach or
shape policy. Equal replaceable/replacement policy is rejected before admission.

Readonly proposal runs the original M30 gate and captures the exact stack, actor
handle and slot. The item must match the host rule and its count must cover cost.
Its private non-Clone proposal owns M30's immutable catalog borrow, copied policy,
world owner, full hit and captured target expectation. It grants no network
identity or client authority. Dropping the proposal discards only a proposed action.

Consuming apply first reruns M30's current owner/binding/revision/residency/reach
and full exact geometry validation. The handle must match. `ItemPlacementWork`
keeps placement/selection credits separate from staging allowances. Before copying,
staging charges actual inventory slot count and the conservative host world-entry
cap. All spent readonly/staging work stays spent on refusal; action allowance
changes only after the joint live commit. Logical work is not physical heap or
elapsed time, and repeated failed/retried calls can spend additional work.

Actor preparation checks exact stack/item/count, actor/global revision successors
and copies a complete bounded Inventory into a private candidate. World preparation
checks actual target expectation and changed outcome, command/notice capacity,
all neighbor coordinates, accounting, sequence successors and actual/prospective
entry caps. It copies only the target editor. Both guards hold exclusive live
owner references; if either preparation fails, dropping any ready guard changes
neither live owner. Conflict and no-change are preaccepted refusals, with no world
step/tick, notices, actor debit/revision or action charge.

The world candidate is built before either live effect, preserving original
configured entry limits, editor tick/revision/generation and dirty semantics.
Snapshot/inventory vectors and simulation reports use fallible reservations.
Existing stable BTreeMap construction/insertion remains infallible allocation and
may abort on OOM during staging; M31 makes no recoverable BTree allocator claim.
At commit all policy failures and fallible work have finished. Direct references
install the staged editor/accounting/step, append seven already-reserved notices,
then install actor inventory/revisions/dirty flag. No allocation, validation,
query, arbitrary callback, I/O or returned error occurs between these live changes.
Standard owned storage destruction may release memory during installation.

The fixed `ItemPlacementReport` contains an ActorDebitReport and original single
SessionCommandResult. Its prepared world result is always an actual changed
Applied event. Exact full-stack cost clears that slot; otherwise identity stays
with the remaining count. Actor revision and aggregate change revision each
advance once, target editor revision/tick and session step each advance once,
both owners become dirty, and persisted generations remain unchanged.

Every returned preaccepted error retains proposal custody inline in
`ItemPlacementFailure`; callers explicitly retry with fresh work or discard it.
M30's world-only path still accepts its existing conflict/no-op attempts. M31
does not silently convert a joint conflict into success or debit for it.

This is synchronous in-memory returned-error atomicity, not a promise against
process kill, forced unwind, allocator abort or programming-invariant failure.
No persistent write/acknowledgment occurs. Existing M21 independent record receipts
and partial failures remain explicit; later checkpointing both dirty owners does
not acquire cross-record disk atomicity or crash durability. M25/M26 Unsupported
recovery capability is unchanged.

Item IDs, costs, cell-center geometry, shapes and replacement rules remain original
host policies. No admitted vanilla registry/data, survival mechanics, body overlap,
multi-block rules, support, loot or authenticated gameplay follows. Source review
and compile/link/lint evidence are separate from unexecuted fixture assertions.
No tests, helpers, geometry queries, providers, filesystem scenarios or runtime ran.
