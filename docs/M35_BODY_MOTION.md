# M35 original host-body motion

BodyMotionIntent carries a revocable host binding token, expected actor revision
and integer-cell MotionDelta. Shape/body catalogs, TouchPolicy, SweepLimits and
work are separate trusted host inputs; none is inferred from wire claims or
vanilla data. The body belongs to the exact process-local actor handle and is
anchored at its cell corner. Missing mover-body policy fails closed. An explicit
empty body has no collisions, while start/end anchors must still be resident.

The readonly proposal resolves current authority/revision and inspects the entire
linear body translation against resident admitted block shapes. It captures actor
position/global change revision and world owner/step plus immutable catalog
references. No actor inventory/position, world state, notices or dirty metadata
changes during capture. Spent query/sweep allowance is not refunded on refusal.

Action checks captured world owner and aggregate actor/world revisions before
fresh work. It resolves the grant/current actor revision and exact position again,
repeats the full sweep, then prepares the actor position/counter guard. Exclusive
actor custody and immutable world/catalog borrows span commit. The guard installs
position and prechecked actor/global revisions, marking actors dirty; no fallible
lookup, callback, allocation or returned error follows the first live change.
Inventory and world metadata are unchanged. Rejection retains the private proposal.

The requested endpoint is committed only if the whole path is clear. There is no
point-only/end-only sampling, partial travel, axis sliding, gravity, stepping,
velocity, body rotation or collision resolution. Exact moving AABB interval checks
cannot skip intervening admitted boxes within the bounded candidate volume.
Limits can conservatively refuse long diagonals/large body extents before any
inspection. Unavailable or unmapped broad-phase cells refuse even when another
cell would already collide. This conservative host policy is not vanilla parity.

Touch Blocks rejects start contact and isolated face/edge/corner grazing. Touch
Allows requires positive-volume overlap during a positive time interval; endpoint
touch and tangent grazing alone permit the path. Hit time is an exact entry
infimum, possibly a boundary that merely touches; it is refusal evidence rather
than a clipping position. Starting overlap refuses even zero requested motion.
Clear zero motion is an accepted host action advancing actor revisions once.

Aggregate/world changes require a fresh proposal. Unchanged captured evidence with
exhausted work may be retried explicitly with new allowances. Real authentication,
actor-vs-actor swept collisions, supported vanilla dimensions/rules and runtime
behavior remain separate gates. Existing persistent partial receipts and blocked
recovery/loading authority remain unchanged; M23 is never launched.
