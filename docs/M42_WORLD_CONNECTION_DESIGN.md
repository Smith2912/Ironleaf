# M42 explicit resident state projection

This original source slice is authored in
`crates/ironleaf-integration/src/section_projection.rs`, exported after separate M41 publication. It is not a packet codec,
registry dataset, chunk wire format or enabled protocol transition. It
connects the current original resident world to caller-supplied numeric state
identities, without inventing mappings or another dispatch queue. It can provide
bounded logical cells to a future independently verified outbound codec.

The source basis is the current `ChunkStore` and `ChunkEditor`,
`WorldSession::resident`, `WorldSession::block`, `ChunkEditor::revision` and the
original16-cell Euclidean horizontal partition. Reads never consult host files
or implicitly load chunks. Public snapshots remain original in-memory objects;
M41 registry/tag codecs establish structural payload framing only and supply no
actual block registry data or state interpretation.

## Useful bounded output

`project_resident_section(session, map, chunk, base_y, limits, credits)`
returning a private `SectionProjection<'a>` borrowing both the immutable
`WorldSession` and immutable validated `StateRegistryMap` for its lifetime. Its
owned logical array contains exactly4096 numeric IDs for an original16x16x16
region, with x fastest, then z, then y. Horizontal cells come from the explicit
chunk coordinate; vertical cells are caller-selected `base_y..=base_y+15`.
Neither height nor indexing is a claim about a release's section packing.

`StateRegistryMap::new` with MapLimits fallibly copies at most4096 caller-supplied
`StateMapping { state: BlockState, external_id: i32 }` entries into private
immutable custody. Reject duplicate source states and negative IDs; explicit
destination aliases can remain allowed as a caller choice. IDs are only
nonnegative signed-VarInt-compatible values, with no actual registry membership,
block property, air identity or default state inferred. Constructor count and
duplicate inspection are independently bounded by the hard4096-entry cap.
Empty maps can be valid but cannot supply an unmapped resident state. The caller
must obtain authorized, correct mapping facts separately; this slice imports no
reference registry data and does not auto-derive mappings from enumeration order.

ProjectionLimits independently caps cells at4096 and mapping comparisons
at16,777,216. Before allocation, credit debit or reads, validate configured hard
bounds, require4096 cells and checked `4096 * actual_map_entries` comparison
allowance, check both chunk origins and their15-cell endpoints in signed i32,
check `base_y+15`, and prove explicit residency. Fallibly reserve exactly4096
result entries before charging the admitted logical allowances. No new buffer
allocation occurs during traversal. A linear map lookup provides a simple
explicit bounded comparison policy; future search optimization must preserve
deterministic mapping and quota semantics rather than silently refill credits.

Immutable session borrows span every sampled cell. On the first unloaded/world
or unmapped-state error, drop staged output and return no partial projection.
Already admitted work is not refunded. Missing map entries fail closed, including
the resident's opaque default state. No world write, owner revision, dirty flag,
tick, checkpoint, file operation, actor permission or implicit registry install
is changed by projection. Logical admitted comparisons/cells are not elapsed
time, allocator overhead, external caller work or repeated-call termination quotas.

## Custody and downstream gates

Projection getters expose borrowed IDs and location/observed world step/editor
revision, rather than a mutable Vec or a public forgeable constructor. The
private immutable session borrow prevents changes or unload/reload while that
projection is live. Session step plus editor revision alone is **not** a durable
freshness token: current load/unload does not advance the step, and a replacement
editor may restart at revision0. Therefore do not add an `is_current` claim using
only those counters. A future owned send queue must add explicit resident
incarnation custody, perform a bounded fresh comparison, or state that it sends
historical snapshot content; none is implemented here.

This output is an original logical projection, not palette bit packing,
section/chunk packets, dimension heightmaps, lighting, biome data or block entities.
M41 nested registry values are structural borrowed NBT, not evidence of valid
registry contents. Actual outbound role IDs, palette rules, counts, indexing,
cross-version state mapping and prerequisite sequence need their own finite
evidence and original implementation before network use. No packet bytes are
invented, authentication bypassed or login/configuration/play phase progressed.

## Source evidence

Six compile-only connected fixtures in
`crates/ironleaf-integration/tests/section_projection.rs` use tiny explicit fictional mappings and
verify the4096 ordered IDs at negative chunk boundaries and signed y endpoints;
opaque default handling; mapping aliases and duplicate/negative rejection;
unloaded and missing-map refusal without partial output; exact versus below
cell/comparison credits and coordinate overflow before debit; and unchanged
resident checkpoint tokens/steps/revisions after success or failure. Lifetimes
provide compile-time custody rather than a runtime mutable escape. Parent alone
may perform compile-only checks; no authored helper, fixture, assertion, compiler,
filesystem scenario, callback, server, game archive, runtime or network is
executed by this design worker.

Only current original repository APIs, local AGENTS policy and the bounded
parent-provided M41 facts relay were read. No external game implementation,
generated data, archive, registry content or runtime oracle was read/imported.
