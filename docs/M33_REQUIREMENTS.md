# M33 original occupied item-placement requirements

This is a trusted-host geometric refusal before the existing M31 changed-only
joint item/world action. It adds no game registry, vanilla hitbox, rule, packet,
authentication or external evidence. Actor inventory/world effects remain private
prepared synchronous changes; cross-record persistence remains independently
committed. No runtime or filesystem scenario is authorized.

BodyCatalog owns a fallibly copied host table keyed by private ActorHandle.
Configured entries/boxes are independently bounded by hard 256/8 caps. Each
BodyBox uses signed local tick bounds within [-65536,65536], strict min < max in
all axes. Duplicate actors reject; duplicate physical boxes may be preserved.
Explicit empty body is nonblocking, while a missing live actor body fails closed.
Old handles cannot silently describe retired/restored actors. Every current live
actor, including the placer, is considered. Actor-cell corners and local offsets
are evaluated in wide arithmetic without truncating signed extremes.

Replacement shapes come from the existing immutable, validated ShapeCatalog.
Missing replacement is an error; an explicit empty shape is nonblocking. Compare
each translated replacement AABB against actor body AABBs. TouchPolicy::Blocks
includes face/edge/corner contact; Allows requires strictly positive overlap in
all axes. A reported overlap identifies the blocking actor; catalog order defines
the bounded comparison order. This table is a host rule, not inferred full-cell
collision for opaque states.

Inspection is readonly and allocation-free after catalog admission. Bound total
actor slots independently at 4096, live actors at 256 and conservative box-pair
work at 65536. Even an empty replacement shape requires every live actor's body
mapping before accepting nonblocking evidence. Preflight numerical/configured caps and sufficient independent
slot/pair credits before charging or actor inspection. Charge conservative work
upfront without refunds even when inspection finds overlap or missing evidence;
document actual versus charged counts. A small or zero admitted credit account
does not authorize unbounded scans. Logical accounts do not prove CPU/heap limits.

Occupied proposal first uses existing readonly item-placement capture, then checks
occupancy under separately supplied immutable catalogs and touch/limits policy.
Capture actor aggregate revision and world step to invalidate cross-owner evidence
after unrelated successful mutations. No debit, world write, notices or revisions
during capture. Public getters cannot forge an apply-capable proposal.

Apply checks captured actor/world revisions, repeats fresh occupancy, then invokes
M31 revalidation and two-guard preparation. Any returned error recovers the private
proposal with no live effect from this action; spent reads/inspection/staging are
not refunded. Missing/revoked authority, changed selection, overlap, stage failure
or notice pressure never produces one half of an item/world change. Both guards
remain ready before the first live write, with no returned error, allocation,
query or callback between their commits. Explicit retry is possible only under
fresh credits and still-current captured evidence; changed evidence requires a
fresh proposal, not silent expectation refresh.

Independent source fixtures should cover original successful capture/commit,
self/other overlap, both exact-touch policies, missing/explicit-empty bodies and
replacement shapes, invalid catalog geometry/caps and signed extremes, independent
work limits, actor/world stale capture, and a returned joint staging/notice failure
with explicit retry. Failure values keep inline proposal custody; any scoped large
error allowance must state its bounded-stack and no-postcommit-allocation rationale.
No helper, geometry, callback, provider, fixture, compiler or runtime is executed
by this reviewer.
