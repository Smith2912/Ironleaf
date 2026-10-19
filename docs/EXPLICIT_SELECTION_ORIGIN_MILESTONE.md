# Explicit origin for original bounded selection

The original controlled digging and placement paths currently check reach,
revisions, material, timing and custody, but do not check intervening blocks.
The original `block_selection` module already supplies exact segment/box
selection, bounded conservative reads, nearest-hit and exposed-face results.
Its old entry point, however, always starts at an integer cell center.

This followup reuses that selector and adds `SelectionOrigin { cell,
local_ticks }` and `select_from_origin`. Each local axis is an explicit integer
in0..1023 on the existing1024-tick cell grid. The absolute origin is exactly
`cell *1024 + local_ticks`, including negative cells. No float is accepted,
rounded or silently snapped. `SelectionOrigin::cell_center` supplies512 on all
axes; the existing `select` delegates through it and retains its contract.

The new entry point validates limits, then local origin coordinates, then delta,
endpoint and conservative-region bounds before any world read or credit debit.
Invalid local coordinates return `SelectionError::InvalidOrigin`. Existing
precharged cell and worst-case box credits, hard limits, checked endpoint and
closed-neighbor bounds remain unchanged. Integer cell times1024 plus a valid
local coordinate fits i64 at both i32 extrema; rational comparisons still use
the existing i128 cross-products and bounded delta denominators.

The segment remains closed at both ends. Every cell touching its conservative
region must be available and mapped, even if a nearer hit already exists.
Empty shape lists explicitly mean pass-through; unknown states never mean air.
Selection still performs no world write. Tied hits retain lexicographic cell,
box-index and X-before-Y-before-Z face order. An origin on or inside a closed
box has no entry face, as before. The original catalog owns its shape copies;
this followup supplies no game shape data.

Independent original tests exercise asymmetric subcell origins, negative cells,
exact fractions and all axes, partial boxes and nearer occluders, origin planes,
inside/tied hits, old-wrapper parity, unavailable/unmapped cells, work bounds
and signed-coordinate extrema. Final immutable checks and review must qualify
these changes; earlier ca7 results cannot qualify new source.

## Active gameplay remains unfinished

This is a reusable geometry foundation, not an active digging/placement guard.
It does not change packets, login, motion, inventories, mining, saved records,
profiles, native startup, the deployment artifact's selected entry point or live
service configuration. No active route selects this origin on a client's behalf.
It does not establish arbitrary-f64 precision, eye height, stance, yaw/pitch
conversion, placement cursor-point policy or vanilla ray semantics.

The active controlled contract currently establishes reach and custody checks;
retained facts do not establish a mandatory vanilla visibility rule. The separate
original resident placement proposal has a nearer-blocker reselection policy,
but that does not silently adopt it for active packets. Stronger active visibility
is a proposed original policy whose origin, aim and precision contract still
needs qualification. This followup does not add that policy or call its absence
a proved vanilla-protocol defect.

The retained ca7 audit identifies source-derived, unexecuted examples: buried
yard material beneath an intact layer can satisfy current mining checks, and a
claimed far face can satisfy placement reach. Those cases remain unresolved by
this API. The six-face offset test in ca7 proves offsets from one fixed viewing
position; it does not prove all faces are visible from that position.

Before activating visibility, qualify the trusted eye/stance/aim and precision
contract. Do not substitute body height or an assumed eye height. Then connect
the shared geometry to current authoritative owners and recheck at START,
immediate STOP, pending-finish admission and delayed completion. Same-cell
fractional movement can change visibility without changing actor revision.
For placement require the first clicked anchor and its visible face, not merely
a reachable destination. Keep cancel available and existing sequence prechecks,
prediction receipts and output-before-commit custody rules. Legacy and resource
routes must be covered together, with real action sequences and failed output.

No new foreign source, reference software, generated dataset, asset or archive
is read or imported. No real client or reference server runs for these tests.
The frozen ca7 source and its full receipts, the historical efcb mapping defect,
main/live ba5 and current physical data are preserved. Current `/app` checkpoint
existence is unknown; earlier sessions/configuration do not prove a current save.
No supported physical export/restore route is established by this milestone.
Exact vanilla generation and controlled-client acceptance remain separate,
unfinished requirements.
