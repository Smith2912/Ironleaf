# Original host-bound placement from resident selection

This connects the original M29 host-shape query to current M22 grants and a single
M27 resident CAS. It adds no packet mapping, authenticated identity, Minecraft
shape data, survival rule, item cost or vanilla placement behavior.

`PlacementIntent` contains an opaque host binding token, expected actor revision
and signed tick displacement. `PlacementPolicy` is selected separately by the
trusted host: selection caps, original cell reach, one replaceable opaque state
and one replacement opaque state. Intent carries neither a shape catalog nor
replacement/policy values. The catalog is already admitted and privately owned.

`propose_placement` takes readonly actors, bindings and resident interactions.
It requires one actor-query and one target-query allowance before admission,
spends the actor allowance, resolves the current binding and actor revision,
requires a resident actor cell and checks per-axis segment reach in widened tick
units. M29 independently enforces its tighter geometry delta/region caps. A full
selection query spends M29's conservative cell/box allowance before its reads.

No hit, origin-inclusive containment with no outward face, coordinate overflow,
out-of-reach adjacent target, unavailable target or nonreplaceable state returns
a typed refusal. Face adjacency is one checked signed-coordinate step. Target
cell reach is independent of segment tick reach. The target query allowance is
spent only when that query is attempted; it never refreshes a future CAS.

The readonly result is a private non-Clone `PlacementProposal` borrowing the
same immutable catalog and retaining copied policy, original intent, actor
position, complete canonical hit, target and observed expected state. It also
captures the existing session's private process owner identity. Public getters
expose observations only; callers cannot forge the proposal or extract a trusted
command. Dropping it discards only the proposed action.

`apply` consumes the proposal. A different world owner rejects before credits.
One actor-query and one action allowance must remain. It spends actor allowance,
live-resolves the binding, checks expected revision, resident actor position and
unchanged saved position, and rechecks target reach. It reruns the complete M29
query against the saved segment, exact catalog and copied policy. The entire
selection hit must match, including state, cell, box index, face and exact fraction.
This catches a nearer intervening shape even when the old anchor is unchanged.
Missing residents or mappings reject rather than granting action through unknown
geometry. Equality proves current observations, not an intervening-change or ABA
history; returning to the same observable geometry can still pass.

The original target expectation remains unchanged. One explicit M27 advance
attempts that target CAS. Changed target state with an empty mapped shape can
therefore produce a normal conflict while keeping the same selected hit. A
changed target shape can instead change selection and reject before CAS. The
returned original vector contains one SessionCommandResult, with editor-local
event metadata; accepted dispatch and changed placement are distinct outcomes.

Every preaccepted error returns the proposal inline in `PlacementFailure`.
Already spent readonly actor or geometry work is not refunded. M27 whole
fanout/coordinate/reservation/session rejection preserves world/notices and action
allowance; earlier readonly checks may have charged work. Successful dispatch
spends the action allowance and consumes the proposal, including a conflict,
no-op or individual edit failure. Returning the original result vector performs
no additional allocation after accepted effects. Callers decide whether to retry
a recovered proposal with new work, explicitly discard it, or request a new one.

Immutable actor/grant borrows and exclusive resident-owner access cover the
synchronous revalidation and CAS. Revocation between proposal and action is
observed; this is not concurrent cancellation of an accepted action. Only changed
world CAS advances dirty revisions and seven neighbor notices. No actor revision,
inventory, grant, neighbor drain, implicit load/save or recovery action changes.
Repeated retries can spend work indefinitely; logical per-call bounds do not
establish global CPU quotas, physical heap limits or runtime acceptance.

Shape selection and replacement do not prove actor collision clearance,
multi-block validity, support survival, material rules, inventory consumption or
loot. An inventory-consuming action needs a new atomic actor/world contract,
including partial-error custody and dirty ownership, before it can be added.
Original shape catalogs remain host data; importing Minecraft registry/shape data
would require independently admitted provenance and separate version evidence.
Real authentication and M25/M26 durable recovery stay blocked. No runtime,
fixture, helper, geometry query, provider or filesystem scenario was executed.
