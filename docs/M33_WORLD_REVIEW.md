# M33 world review

The world worker authored `crates/ironleaf-integration/src/occupancy.rs` and its
contract document from agreed original bounds and existing source interfaces.
No external implementation, game archives, shape/registry data, assets or runtime
oracle were read or imported. This records source evidence, not runtime testing
or gameplay compatibility.

Initial self-review covers validated immutable catalog construction, actual-box
maximum charging, complete live mapping before collision results, included placer,
inclusive versus strict touch policy, signed checked global coordinates, physical
vacant-slot accounting and all-or-none credit preflight. Inspection is readonly
and allocates nothing; charged allowance remains spent on accepted errors.

The Actors additive inspection API was source-read: `slot_count` exposes physical
slots, `count` exposes occupied count and `handle_at_slot` returns exact current
owner/slot/generation handles. Existing `view` remains readonly. No storage schema
or mutation behavior is implied by those getters.

The root's final `occupied_placement.rs` and `M33_OCCUPIED_PLACEMENT.md` were read
without a required correction. Private immutable item/body/shape policy and
captured aggregate actor revision/world step remain in the proposal. Apply checks
those sequences before fresh occupancy credits, repeats inspection, then uses
M31's authority/geometry/private staging path. An item refusal reconstructs the
whole occupied proposal; there is no postcommit fallibility or actor exclusion.

All nine independent `tests/occupied_placement.rs` bodies were read without a
required correction: readonly and repeated inspection, placer/other overlap,
exact face contact under both policies, missing versus explicit empty mappings
even for empty replacement, immutable geometry copying and signed i32 extremes,
independent limit/credit preservation, actor/world stale observations before new
credits, notice-pressure custody/retry and revoked authority after inspection.
The two physical actor slots and conservative pair charges agree with assertions;
the actor-corner full-cell body touches target cell three from placer cell two.
The source-only temporary-root scenarios and all assertions remain unexecuted.
