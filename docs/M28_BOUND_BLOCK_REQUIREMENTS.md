# Proposed M28 bound resident block intents

Status: REVIEWED HISTORICAL DESIGN. M27 is separately published; the selected M28
implementation subset and frozen API are described in M28_BOUND_BLOCKS.md. This
requirements document records the independently drafted proposal, not runtime
evidence. This original host policy connects existing Actors/Bindings
to the M27 ResidentInteractions owner. It establishes no authenticated
network identity, vanilla reach, inventory cost, breaking rules, loot or gameplay
permission. Code and prospective fixtures are separately authored/reviewed;
no runtime is delivered or executed by this document.

## Pending custody and authority

A bounded FIFO stores a private-process `BindingToken`, an expected actor revision
and an existing `BlockCommand`. Enqueue stores requested fields, not a resolved
actor handle or a claim that the host grant remains current. Tokens come separately
from trusted host custody; parsing cannot manufacture them or establish authority.
The host still chooses the correct Actors, Bindings and interaction owner/world
association. Neither a token nor a host player key proves authentication.

Dispatch borrows Bindings and Actors immutably for the entire synchronous call,
and ResidentInteractions mutably. Resolve every selected pending token against
the current registry/live actor during dispatch admission, then inspect its current
readonly view. Reject a stale/foreign/revoked token, missing actor or unequal actor
revision as an individual outcome. Require the actor's current integer cell to be
resident in this interaction session, without loading. Use one conservative
resident-query allowance per selected intent, including failed authorizations.

Reach is an original caller-selected nonnegative bounded Chebyshev distance.
Compute each target-minus-actor coordinate in i64, take its absolute value in i64,
and compare the maximum to the configured reach converted to i64. The full i32
coordinate difference fits i64, including MIN/MAX endpoints. No floating point,
line of sight, shape, eye position or game reach number is inferred. A target need
not be queried during authorization: the normal CAS later reports unavailable,
conflict or applied state. Actor residency and reach do not grant game permissions.

## Whole-dispatch rejection and accepted outcomes

Select a bounded whole pending batch, without popping it. Before any world effect,
check pending/count limits, checked dispatcher step successor, operation/query
credits and conservative checked `7 * selected_count` neighbor capacity. Validate
all selected center/six-neighbor coordinates under M27's conservative Boundary
policy, even when an intent might later fail authorization. This deliberate policy
prevents deferred fanout overflow and does not describe vanilla world edges.

Fallibly reserve the actual bounded outcome vector, authorized-command vector and
original-index mapping and an all-selected-command vector before authority queries.
Use M27's crate-private pure `preflight_advance(&[BlockCommand])` over all selected
commands, with the same count/fanout/coordinate checks and no allocation or effects.
A dry run must never increment
session metadata or publish notices. No infallible allocation may be introduced
between a successful CAS and its returned result/notice custody.

Resolve and validate selected intents in FIFO order immediately before admitting
their commands to this call's private filtered dispatch. Store individual failures
in the preallocated outcome map. Keep authorized commands in their original order.
Call M27 advance exactly once for this filtered batch; do not invoke it once per
intent. Its whole-step failure must preserve the pending queue, queue step and
caller credits and return a whole-dispatch error with no world edits/notices.
Internal staging allocations may be dropped, and readonly authority checks need
not be undone. Those bounded queries can have occurred even though the rejected
call leaves credits unchanged; credits account accepted work, not every attempted
query or a CPU deadline. M27's own complete preflight still occurs before effects.

On accepted dispatch, consume all selected intents and their conservative operation
and query credits, including authorization failures. Report each original index
with a binding/actor/revision/residency/reach error or its actual CAS result.
Conflicting authorized CAS is an accepted per-command result and creates no change
notice. Successful changed CAS creates M27 notices; no-op/error does not. Repeated
commands retain serial world dependencies through the single normal apply_step.
Report allocation and index merge must already be preflighted. Queue cancellation
discards only pending requests and cannot reverse accepted world changes/notices.

If no intent is authorized, consume the accepted requested batch and report its
individual failures without calling a zero-command world step. Empty and
all-invalid dispatch advance the dispatcher step while leaving the world step
unchanged; empty dispatch charges zero operation/query credits.

## Why batch authority checks remain current

The immutable Actors/Bindings borrows exclude mutation by this call. Block CAS
does not mutate actor position, inventory or revision; M27 introduces no external
callbacks, loads or grant changes. Consequently ordered admission checks and one
filtered world step have no intervening actor/grant mutation. Revocation takes
effect before the next dispatch, not concurrently inside an accepted synchronous
batch. No mutable-reference escape or arbitrary callback may be added silently.
If future commands move actors, consume inventory, revise actor metadata or permit
registry mutation, this proof no longer applies: do not reuse the admission design
without a new staged serial-authorization/effects contract. No stale resolved handle
may survive into a later public dispatch.

## Independent prospective evidence

Source fixtures should cover revoked/foreign tokens, regrant, retired/reused and
restored actor owners; stale revisions; unavailable actor cells; exact/below reach
and signed MIN/MAX subtraction; adjacent negative chunk routing; CAS conflict and
two same-cell serial commands; invalid authority creating no notices; conservative
fanout/coordinate/work failures retaining queue/world/credits; all-invalid batch
without a world step; capacity/cancellation; and accepted generated-terrain edits
whose notices and subsequent support proposals preserve dirty checkpoint custody.
No filesystem, callback, test or runtime execution is authorized here.

LoginGate remains blocked. Release packet semantics, actual permissions, lawful
registries/data, vanilla block interactions, durability/recovery and observed
runtime acceptance remain independent evidence gates. No external source,
implementation, data or new dependency was retrieved for this original proposal.
