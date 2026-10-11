# M30 world-team placement source review

Read the original `task/m30-draft/placement.rs` prototype as source text after M29
geometry documentation was ready. It was outside Git/Cargo at initial review and
depends on the separately reviewed original selection API. No compiler, tests,
helpers, callbacks, filesystem scenario, sockets or runtime were executed by this
reviewer. No required production correction was found.

`PlacementProposal` has private fields and no public constructor. Proposal creation
captures one validated hit, actor position, fixed adjacent target, exact target
expectation, trusted policy/intent, process-local world owner and an immutable borrow
of the same private shape catalog. Hit/fraction views cannot manufacture a proposal.
Keeping the catalog borrowed prevents mutation or substitution throughout proposal
custody. A proposal is an original readonly host action request, not authenticated
identity, game permission, release packet semantics or a durability token.

Initial authority resolves the current binding against immutable Actors, compares
expected actor revision and requires the actor's current cell to be resident.
Tick displacement reach and target-cell Chebyshev reach are independent original
caller policies. Absolute i32 tick components are widened safely, and u32 cell reach
times 1024 fits u64; full signed cell differences fit i64. Geometry uses exactly the
actor's cell center under M29. No game eye position or reach number is inferred.

The full selection must succeed over all conservative candidate cells. NoHit rejects;
an origin-inclusive face None rejects placement; face adjacency uses checked i32
arithmetic. The adjacent target must fit reach, be resident and equal the host-selected
replaceable state before its actual state is captured. Proposal creation edits no
world/actor data and publishes no notices. Unknown mappings/residents fail closed.

Application first rejects a different process-local WorldSession owner before work
charges. It then re-resolves binding/revision/resident authority, verifies captured
actor position and reach, and repeats the complete M29 query with the same borrowed
catalog, delta and policy. Exact hit equality includes state, cell, physical box index,
entry face and canonical rational parameter. A missing/changed hit, unknown cell or
mapping rejects with the complete proposal returned inline. This is stronger than
checking just the old selected cell, and performs no automatic replacement selection.

Captured target expectation is never refreshed. After successful revalidation, one
ordinary M27 CAS step submits that exact expected state and trusted replacement.
Intervening target changes can produce a normal accepted CAS conflict when selection
still matches; if they change the selected geometry, full reselect instead rejects.
Changed accepted writes produce M27 notices, while no-ops/conflicts/failures retain
normal per-command outcomes. Actor state and inventory/revision/dirty metadata are
immutable throughout this action; grants cannot change during the synchronous borrow.

Readonly authority/selection/target query credits can be spent before a later
rejection and are not refunded. The action allowance is checked before application
and charged only after an accepted M27 advance, including accepted per-command
conflict or edit failure. Outer interaction rejection returns proposal custody with
no world/notices mutation. There is no fallible allocation or returned whole error
after accepted effects. The scoped inline large-error allowance avoids allocating
while returning the rejected proposal. Original catalog/selection credits retain
their independent bounds and arbitrary repeated calls have no cumulative deadline.

Lifecycle changes to the same session do not silently authorize a proposal: current
actor/grant, complete selected geometry and captured CAS expectation are evaluated
again. This does not reserve a world against future changes or confer inventory cost,
occupancy rules, loot, authentication or permission proof. LoginGate and production
recovery remain independent blocked gates; the status executable exposes no placement
or gameplay path. Fixture and compile-only evidence are separate from this source
review and do not establish observed behavior or game compatibility.

Final read-only review covered promoted `src/placement.rs`, `tests/placement.rs`
and `M30_PLACEMENT.md`. The production change from the draft uses public
`select_resident` rather than constructing the private adapter directly; it retains
the same resident-only query contract. No required correction was found in source,
documentation or eight independent prospective fixture bodies.

The fixtures' actor-cell-two center is tick 2560 and anchor-cell-four lower face is
4096, so the 2048-tick segment enters at 1536/2048 = 3/4 with NegativeX and adjacent
target cell three. Each initial/repeated query's bounding region contains three
cells. Six-cell initial/action and nine-cell initial/rejected/retry credits match
the full-query policy. Capacity failure preserves proposal/world/notices and action
credit while retaining spent readonly work; explicit cancellation enables a fresh
charged retry without undoing earlier accepted edits.

Other bodies check revoke/regrant, independent inventory-operation revision change,
different world owner and zero action precredit rejection, changed anchor or nearer
shape invalidating selection, empty-mapped changed target producing a captured-value
CAS conflict, and unknown mapping/residency, reach, inclusive origin and nonreplaceable
target gates. Readonly proposals preserve dirty tokens; accepted changed placement
invalidates the old world token and creates seven notices while actor inventory and
revision remain unchanged. Rejected and conflicting operations retain current data;
no proposal refreshes its target expectation. Scoped lint allowances retain explicit
arguments and inline rejected-proposal custody only.

These expected values were assessed from source and literal arithmetic, without
executing helper calculations or geometry calls. Allocation failure and
defensive ActorMoved/adjacency-overflow paths remain source-reviewed, not forced by
these fixtures. Final world review evidence is frozen for parent compile-only
validation and publication; it proves no observed placement/game acceptance.
