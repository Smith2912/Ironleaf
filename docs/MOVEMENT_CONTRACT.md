# Original point movement contract

`ironleaf_sim::movement::move_point` moves a caller-owned integer-cell point using
caller-supplied block queries and a solid-state predicate. This is an original
mutation policy authored from the milestone requirements. It makes no Minecraft
AABB, gravity, entity, tick-rate or gameplay compatibility claim.

`MotionDelta` contains signed i32 X/Y/Z distances. `MotionLimits` contains a u32
maximum total requested Manhattan distance and a usize maximum query count. The
distance limit measures the requested delta even when a solid cell would stop an
axis early. Unsigned absolute values and checked u64 addition handle i32::MIN.
Each requested endpoint coordinate must fit i32. Distance rejection precedes
endpoint rejection; both occur before either callback. Endpoint checks are
conservative even when a collision would prevent reaching that endpoint.

The starting actor cell is queried first and must be available and clear. A solid
starting cell returns `StartingBlocked`; a failed query returns `World(error)`.
Zero delta still requires this query. The budget is checked before every query,
including the starting query, and a zero budget returns `QueryLimit` without
calling either callback. A successful query is passed to the solid predicate.

Movement visits adjacent unit cells in X, then Y, then Z order. An encountered
solid cell is queried but never entered. It sets the corresponding `blocked_axes`
flag and stops that axis; later axes start at the last accepted clear position.
Successful collision-limited motion commits that position and returns it with
the X/Y/Z flags and the actual number of queries, including the starting cell and
queried solid cells. An untouched or fully traversed axis has a false flag.

All movement is staged locally. Any returned error preserves the actor's original
position, including a query-budget or world error after earlier clear cells.
Callback effects such as counters or external state changes are not rolled back.
Callbacks should provide stable results when deterministic results are required.
The primitive itself performs no allocation, world mutation, disk I/O, loading,
checkpoint, tick advancement or implicit retry. It does not catch callback panics.

The maximum attempted query count is bounded by the query budget and by one plus
the requested distance. Limits do not guarantee a complete traversal: query
exhaustion can reject a movement whose distance passes preflight. The caller owns
the solidity policy; no state number has a built-in gameplay meaning.

The eight independently authored pure fixture bodies in
`crates/ironleaf-sim/tests/movement.rs` cover exact X/Y/Z traversal, collision
continuation, distance and endpoint extremes before callbacks, i32::MIN with a
small query budget, starting-blocked and starting-world failures, budget rollback,
later unavailable cells and visible callback effects, and zero delta with one
query. Their source was reviewed; this team did not execute or compile tests.
The lead owns compile-only validation and the read-only session adapter.

No external implementation, decompiled code, source assets or imported game data
informed this primitive. Existing project provenance and GPL-3.0-only apply.
