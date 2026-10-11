# M35 original whole-path body motion requirements

This original trusted-host slice moves an actor's cell position only after a
readonly swept-volume refusal check against resident host-defined block shapes.
It is no vanilla physics, player packet, gravity, clipping/sliding, interpolation,
cross-actor collision, auth or registry claim. Catalog/body policies remain
immutable caller-admitted evidence, never chosen by intent bytes.

MotionDelta is integer cells. Independently bound admitted Manhattan distance by 64 cells,
candidate region by 4096 cells and conservative box-pair work by 262144. Check
position successors, numerical/configured bounds and whole-path candidate work
before queries/charges; require independent cell and pair credits together and
charge upfront without refunds after inspection starts. Local body offsets remain
corner-relative validated ticks, not full opaque-state cubes or inferred vanilla
bodies. Missing mover-body mapping fails closed; explicit empty body is nonblocking but
requires resident start/end anchors. Candidate residency/state mappings must all
be known, even after an earlier collision is detected.

Sweep the translated body's entire path, including intervening cells and diagonal
contact, rather than testing only destination or axis-order stepping. Evaluate
integer/rational entry/exit facts exactly in wide checked arithmetic. Allows
requires positive intersection; Blocks includes closed contact, including
face/edge/corner. Starting overlap and zero motion have explicit original policy.
A collision rejects the whole motion: do not silently clip to a contact or accept
a partial endpoint. Earliest ties must be deterministic by cell then physical
body/world box indices. Invalid evidence is an error, not an implicit air cell.

The private proposal captures actor handle/start, actor aggregate revision,
world identity/step and immutable catalogs after trusted binding and expected
actor revision validation. Proposal changes neither owner. Apply validates current
binding, captured owner/observations and start again, performs fresh readonly full
sweep, then privately stages a checked actor position/revision successor.
Commit is infallible through exclusive references after all fallible work, with
no callback, allocation or query after the first live effect. Inventory and world
content/step/notices remain unchanged. Returned failure keeps the private proposal
for explicit retry/discard; reads/work spent are not refunded.

Successful motion may make actor dirty and stale actor checkpoint tokens while
leaving world tokens valid. Returned refusal cannot move or change actor metadata.
Clear zero motion is an accepted original host action advancing actor and aggregate
revisions and marking actors dirty once. It still checks overlap and anchors.
Process abort/allocator failure and independently
committed disk records remain outside source-level returned-error custody.

Author eight to ten prospective fixtures for clear motion/custody; tunneling with
clear end; diagonal grazing/contact and starting/zero conditions; missing policy,
mapping/residency; preflight credit/cell/pair/distance/coordinate bounds; revoked
and stale observations; inventory-preserving commit; and recoverable proposal retry.
Only original repository helper code may be reused. No helper, geometry, fixture,
filesystem scenario, callback, provider, compiler or runtime is executed by workers.
