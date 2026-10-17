# M36 prospective actor collision review

The world worker authored the outside-Cargo original actor-sweep draft at
`task/m36-draft/actor_sweep.rs` and reviewed its bounded geometry/accounting
against M35's agreed exact interval contract. No external implementations,
game archives, body/registry data or runtime oracle were read/imported. Active
M35 source/Cargo remained untouched. Parent publication, kernel integration and
compile evidence are separate from this source review.

The draft validates the exact mover handle and immutable body mapping, physical
slot/live bounds, Manhattan distance, checked endpoint, conservative pair product
and independent credits before scan effects. Every live actor needs explicit
mapping even when the mover is empty; only the mover is excluded from overlap.
Both scans and all geometry are readonly, allocation/callback/world-query free.
Earliest exact entry infimum ties retain stationary actor slot then moving/fixed
box indices. Charged logical slots/pairs are distinct from actual lookup and
coordinate-operation counts; retained work is not refunded on accepted errors.

The parent read the actor-sweep draft without a reported required correction.
The world worker independently read `task/m36-draft/body_collision_motion.rs`
without a required correction. Capture first uses M35 authority/world inspection,
then stationary actor-body inspection. Apply rejects captured world owner/step and
aggregate actor revision before fresh authority and actor sweep, then invokes
M35's repeated authority/world inspection and private position guard. Immutable
catalogs and original intent remain bound throughout; a nested refusal recovers
the complete proposal inline. No query/fallibility follows the live position
commit. Success deliberately spends three authority credits (capture, outer
apply and nested M35 apply), with independent repeated actor/world sweep quotas.
This stage precedence does not select a globally earliest obstacle across world
and actor catalogs; it rejects in the documented stage order.

The future shared `box_translation_time` kernel must remain crate-private and
document bounded validated inputs. Both original users construct global corners
from i32 cells, checked offsets bounded to +/-65536 ticks and distance at most
64 cells; coordinate differences remain below 2^43 and positive moving
denominators at most 65536. i128 comparison products fit. The existing clipped
interval semantics and nonnegative reduced fraction conversion are preserved;
the crate-private fraction comparator cross-multiplies bounded normalized values.
These are internal caller preconditions, not a public unchecked geometry parser.
After parent-reported M35 publication
`fdb82075ac2dd2ceb74ded4b3f5cdbeafb60b451`, the world worker independently read the
promoted `src/actor_sweep.rs` and `src/body_collision_motion.rs`, additive
crate-private `BodyMotionProposal::actor_handle`, module exports, and shared
`body_sweep::box_translation_time`/fraction comparator. No required correction was
found. The helper delegates directly to M35's existing interval kernel and
reduced-fraction conversion with documented bounded internal preconditions; the
original world sweep algorithm is unchanged. The fraction comparator retains
exact cross-product order. Both public input paths validate geometry, distance
and coordinate bounds before invoking the internal helper.
All eight bodies and helper source in
`crates/ironleaf-integration/tests/body_collision_motion.rs` (the exact promoted
draft copy) were read independently without a
required correction. Assertions cover stationary-body tunneling at 1/3 with
physical slot/duplicate-box ties, isolated diagonal contact at 1/2 and starting
overlap at 0/1, complete missing mapping even with an empty mover, independent
slot/live/distance/coordinate/pair/work caps, connected clear commit with three
authority credits and two actor/world inspections, changed other actor/revoked
binding refusals, actor then delegated-world work failure with retained proposal
retry, and world-stage refusal before actor work. The pure helper bounds normal
actors to three; the explicit live-limit probe admits exactly 257 for rejection
before catalog scanning. Signed extrema use empty geometry without truncation.
Pair and slot allowances, unchanged inventories/world tokens, consumed readonly
credits and explicit retry assertions agree with the source. No
compiler, test, helper, callback, filesystem scenario or runtime was executed by
this worker. This is not gameplay parity, authenticated authority, physical
memory/timing evidence or durable recovery verification.
