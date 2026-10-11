# M40 incoming body clearance and custody review

`crates/ironleaf-integration/src/body_admission.rs` adds
`inspect_incoming_body`: a readonly incoming body at a supplied cell corner
against every current live actor. There is no mover handle, self exclusion,
relative velocity, world read, callback, allocation, loading or live mutation.
Body offsets use signed integer ticks, 1024 per cell. This is original host policy
and establishes no Minecraft entity, spawn rule, authentication or physics parity.

Direct public body slices are validated before work: at most eight boxes, each
strictly nondegenerate on all axes, with offsets within -65536..65536. Reused
ActorSweepLimits must not exceed distance64, physical slots4096 or box pairs16384;
distance is zero for this operation. At most256 live actors are inspected.
Configured zero limits are allowed. Checked i64 cell-corner multiplication and
offset addition preserve the full signed i32 cell range without float conversion.

Before reads, the operation preflights and charges the physical slot allowance
and conservative `live * incoming_boxes * catalog_actual_maximum_boxes` pair
allowance. Policy/body/count/work refusal leaves credits unchanged; after
admission, missing mapping or collision does not refund charges. The first
bounded pass verifies every live actor mapping, even for an empty incoming body.
Missing later mappings therefore precede earlier known collisions. An explicitly
empty incoming or existing body is nonblocking once every required mapping exists.
Logical quotas bound admitted scans/comparisons, not actual read counts, elapsed
time or a global repeated-call CPU quota.

The second bounded pass reuses the original M35 exact interval kernel with zero
translation. Blocks includes face, edge and corner contact; Allows requires
positive overlap on every axis. Every qualifying zero-motion collision has exact
entry fraction0/1. Traversal makes ties deterministic by physical actor slot,
incoming box index and existing box index. A collision returns typed
IncomingBodyError::Blocked with the live handle and exact fraction; a clear
report captures pre-admission global actor revision and logical charged counts.

Five original pure fixture bodies in
`crates/ironleaf-integration/tests/body_admission.rs` cover face/edge/corner versus
positive overlap; missing later mapping including empty incoming; physical-slot
and repeated-box ties; malformed boxes and independent policy/work refusal;
signed corner extremes, empty actors and the hard257-live refusal. They inspect
unchanged actor state and exact credit admission. These are authored source
expectations, not executed results.

This worker independently read the complete parent wrapper
`crates/ironleaf-integration/src/resident_actor_admission.rs` and its three fixture
bodies in `tests/resident_actor_admission.rs`, without a required correction.
Readonly zero-motion world evidence precedes all-existing-actor clearance.
Failures retain the incoming owned actor/inventory and already spent inspection
credits. Prepared actor admission owns incoming custody and private direct owner
references; actor slot generation, count and global revision successors are
validated before publishing the handle. Fallible owned catalog staging finishes
before the first live write. Final actor commit and catalog installation contain
no callback, query, allocation or returned error under the exclusive borrows.
World state and world step remain unchanged; no binding is granted implicitly.

The new actor/catalog staging paths in `actors.rs` and `occupancy.rs`, four public
`tests/actor_admission.rs` bodies and one private admission-counter body were also
read without a required correction. They preserve incoming custody on capacity,
inventory, generation and global counter refusal; cancel/drop leaves owners
unchanged; staged catalog copies retain configured limits and are independent of
source slices. Explicit cancellation recovers inventory; dropping incoming guard
custody can discard it and is not automatic persistence.

The complete M39 configuration codec and ten fixture bodies were reviewed as a
separate prerequisite, including final ASCII `\u{1f600}` corrections at all three
UTF-16 boundary repeat sites. No remaining correction was found. That codec is a
pure bounded derived-reference candidate and activates no transition, NBT,
registry, authentication or handler.

No helper, fixture, assertion, compiler, filesystem scenario, callback, runtime,
network, game archive, external implementation or data was executed or imported
by this worker. Parent compile-only evidence and peer reviews are separate.
