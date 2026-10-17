# M34 occupied queue review

Read-only review of crates/ironleaf-integration/src/occupied_placement_queue.rs found no required
production correction. Independent hard pending/dispatch caps bound reserved FIFO
storage and actual result reservation. Request credits and sequence successor are
preflighted before effects; failures preserve pending and owners. Accepted requests
run serially, capturing and revalidating occupancy under current aggregate actor
revision/world step. Thus earlier successful action does not automatically stale
the next unrelated actor's fresh proposal. Individual errors preserve earlier
successes, consume accepted requests and retain failed-action proposal custody.

Full original intents, physical queue indices/tokens and post-request owner
metadata are returned. Immutable catalog/body borrows survive in retained
proposals. Scoped large_enum_variant allows bounded inline failure custody rather
than introducing a fallible box allocation after an earlier request commits.
Actual result capacity is reserved before the loop. Existing per-action staging,
inspection and map allocation limits remain separate from request allowances.

Six prospective connected bodies at crates/ironleaf-integration/tests/occupied_placement_queue.rs
cover whole refusal/empty/cancel; two actor serial successes; missing-body failures;
same-actor stale revision; later inspection-work action failure and explicit retry;
and notice-failure custody after queue consumption. Original actors x2/x8 select
anchors4/10 and place3/9. Explicit-empty body maps charge zero box pairs but two
reserved actor slots per inspection. Two successes perform four inspections and
spend eight slots. The depletion case grants six slots so the second capture
succeeds, its apply fails without another charge, and the current proposal survives
for retry. The same-actor case retains target credit so its revision check is
reached instead of an unrelated work rejection.

No compiler, test, helper, geometry, filesystem scenario, callback, provider,
runtime, network or imported game source/data is used by this reviewer. Drafts
were promoted after the lead verified separate M33 publication. Compile-only
checks and publication are owned by the lead.
No new auth, vanilla body semantics, release schema or durability claim follows.

World independently reviewed the draft production and all six bodies with no
required correction, including current capture after first commit and six-slot
second-apply failure retaining retry custody.
Simulation independently reviewed all six bodies with no required correction.
Lead caught an unused BindingError import in the draft fixture source; it is
removed. No behavior changed.
Lead compile-only checking also found an unused TARGET constant. The existing
two-actor success body now directly asserts changed states at TARGET and x=9,
adding connected world-effect evidence without changing the six-body count.

Read-only review of integration retained_sizes.rs and M33_RETAINED_SIZES also
found no correction: the 21 named size_of ceilings, checked fixed-value sum and
256-row M32 result/pending products are compiler-evaluated payload bounds. They
explicitly exclude owned allocations, allocator overhead, previous batches and
compiler-created stack frames/depth. No actual target width is inferred or probed
by this reviewer. M34's different result type requires its own renewed budget.

The promoted M34 module now provides this renewed budget: named immutable width
statics for its inline error/result/intent, 1024-byte individual error/result
ceilings, checked 256-row result product at most 256 KiB, pending product at most
32 KiB, and expanded fixed-value sum at most 16 KiB. Source review found no
correction. Compiler evaluation fails closed on overflow/ceiling violation; it
does not execute a helper. These are authored logical payload budgets with the
same allocation/stack-frame exclusions, not a universal size or runtime guarantee.
