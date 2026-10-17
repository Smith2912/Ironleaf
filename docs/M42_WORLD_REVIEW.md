# M42 resident projection source review

The world worker authored the complete production module and six fixture bodies/helpers, now exported at crates/ironleaf-integration/src/section_projection.rs and linked at crates/ironleaf-integration/tests/section_projection.rs. Simulation, protocol and root independently reviewed all source and fixtures without a remaining correction. Root performed compile-only checks recorded in M42_INTEGRATION.md. No worker executed a helper, assertion, compiler, fixture, filesystem scenario, runtime or callback.

This slice uses only caller-declared opaque nonnegative ExternalState identities
represented by private ProjectedStateId values. Unique source states, bounded
fallible map copy and explicit destination aliases establish one unambiguous
map lookup; they prove neither registry membership nor semantic agreement with a
game release. No default/air ID, registry data, palette, bit packing or packet
ID is inferred. Local AGENTS and the bounded M41 facts relay were read; no
external implementation, archive, generated registry data or runtime oracle was
read/imported.

All configured hard bounds, full4096-cell requirement, checked worst comparison
count, signed chunk-origin/endpoints, vertical endpoint, explicit residency and
independent credits are checked before allocation or debit. Exactly4096 output
values are fallibly reserved before admission; each nested cell loop uses
preproved i32 coordinates and performs readonly resident reads plus bounded
linear mapping lookup. Missing state/world evidence returns no partial output.
Already admitted logical cells/comparisons are not refunded on such a refusal.
Constructor duplicate inspection is separately bounded by4096 entries. Logical
comparison admission is conservative full cell-count times actual map-count,
even when an early lookup succeeds; no caller ledger is replenished.

Private SectionProjection custody retains immutable borrows of the session and
validated map. Readonly getters expose IDs and counter observations; no owned
output escape, mutable owner escape or false is_current token is offered.
Current session load/unload can replace an editor without advancing world step,
so future owned send custody needs a separate incarnation/freshness contract.
Projection changes no block, dirty flag, tick, step, checkpoint or phase.

The six fixture bodies cover original x-fastest/z/y indices1/16/256/4095 at
negative chunks and y=-7; four changed states yield world step1/editor revision4;
fulli32 horizontal/vertical endpoints; owned source-map copying and aliases;
missing default and final cell failures with complete conservative debit;
independent policy/credit limits and exact4096 admission; and unloaded/overflow
refusal before debit. Success and failure preserve existing checkpoint tokens
and resident accounting. Bounded owned temporary-root acquisition/cleanup is
authored fixture source only, not filesystem execution evidence.

M41 production nested-codec/frame review was performed separately as a
prerequisite: aggregate counters, hard traversal depth, private immutable views,
exact payload boundaries and explicit frame-family policy checks appeared sound.
M41 fixture review is recorded separately after its producer freezes source;
M42 does not install registry content, authenticate identities or enable play.
