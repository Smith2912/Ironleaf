# M34 bounded serial occupied placement

OccupiedPlacementQueue stores original item intents under independent pending and
dispatch caps of 256. Immutable body/block catalogs and trusted item/touch/limits
policy are supplied at dispatch. Tokens remain host grants, not wire identity.
Existing lower-level original placement primitives remain separately available;
this occupied path explicitly selects the body gate.

Whole rejection checks count, checked sequence, request credit and fallible actual
result reservation before owner effects or work consumption. Accepted requests run
serially. Each newly captured proposal sees current actor aggregate/world step
after prior successful commits, then rechecks occupancy and M31 joint conditions.
There is no batch-wide frozen authorization or stale aggregate capture. Invalid
per-request authority, geometry, policy or work is an individual result; all
accepted requests are consumed and earlier successful effects are retained.

Every row preserves original intent/index/token, dispatch sequence and post-request
owner revision/step. Action failure retains the private occupied proposal inline;
explicit retry needs fresh work and still-current captured evidence. Cancellation
clears pending requests only. No allocation to record a later failure occurs after
an earlier request succeeds: the complete result vector is reserved first. Empty
accepted dispatch advances the queue alone.

Compiled value/count ceilings independently bound the occupied error/row at 1024
bytes, 256-row result payload at 256 KiB and pending-intent payload at 32 KiB. M33's
conservative fixed-object sum plus these two new retained values must fit 16 KiB.
These are target-evaluated logical payload budgets, not total heap/stack limits.
Caller-retained prior batches, allocator capacity and owner/candidate data remain
outside them. See M34_COMPILER_SIZE_REPORT.md for static installed-target evidence.

Body inspection remains readonly and original host geometry. No disk transaction,
authenticated gameplay, vanilla body/placement parity or recovery authority is
added. Existing ordered partial checkpoint receipts stay explicit; M23 stays unrun.
