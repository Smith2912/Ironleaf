# M29 original block selection review

Independent frozen production, contracts and eight authored pure in-memory fixture
bodies were reviewed without a remaining correction. Scope covers validated caller
shape bounds, closed candidate
cells, exact rational slabs/ties, whole candidate/work preflight and unknown-region
failure despite earlier hits. No geometry query, callback, helper, fixture,
compiler, filesystem scenario, runtime, network or external research is executed
by this reviewer. Opaque states/shapes remain original host policy, not game data.

## Source findings

The private catalog validates complete borrowed state/box input before fallible
actual-count copies. Distinct states, bounded entry/box counts and strict local
extents prevent bypass through owned shape storage. Empty mappings mean explicitly
pass-through; missing mappings remain errors. Identical boxes are allowed and
retain physical indices. Source fixtures verify caller box mutation leaves the
copied catalog unchanged; the parent-requested explicit assertion reads that mutated
input too, preserving copy evidence and resolving its unused-assignment lint.

Selection rejects policy, zero/delta, checked-coordinate, candidate-volume and
credit failures before any query or charge. The full closed bounding region uses
Euclidean floor plus the adjacent lower cell when its minimum is a grid boundary.
All candidate cell coordinates fit i32, while center ticks, endpoints and slab
differences use i64. Denominators remain positive; clipped rational comparisons
widen to i128. Canonical reduced fractions have nonzero denominators including
zero at 0/1. Closed parallel slabs, inclusive origin containment and finite endpoint
touches remain explicit rather than floating-point epsilon policy.

Admitted queries spend the complete volume and volume times the largest actual
catalog box count before reads, without refunds. Full lexicographic enumeration
does not return early on a hit: later unavailable or unmapped cells reject the
query. Equal fractions retain earlier cells, then earlier box indices; slab face
ties retain X before Y before Z. The resident wrapper performs no writes/loads.
Arbitrary generic BlockWorld interior side effects and latency remain external.

## Eight prospective fixture bodies

Fixtures cover catalog copy and malformed/duplicate/cap rejection; closed positive
and negative endpoint hits at 1/1; lexicographic cell/box ties and diagonal face
priority at 1/2; coplanar partial geometry, inclusive inside at 0/1, partial misses
and explicit empty shapes; known earlier hits followed by unavailable/unmapped
cells; no-query policy/delta/volume/coordinate failures; signed cell extrema at
1/2 and the 65536-tick edge at 127/128 across 65 cells; and independent cell/box
credit rejection plus max-box no-refund reservation for empty queried states.
World and simulation independently reviewed all eight without required correction.
The fixtures use only an in-memory fake provider and authored states/boxes; none
was executed, and no captured game geometry or external expected data was imported.

Read M29_SELECTION and M29_INTEGRATION_REVIEW contracts against the final source.
Logical caps bound at most 4096 reads and 131072 box attempts, not total allocator
memory, callback/OS time, global termination or observed geometry correctness.
Catalog allocation errors and private fraction invariants remain source evidence.
Parent compile/link/lint results are separate, never fixture/query execution.
No game registry, eye position, physics, authenticated gameplay, vanilla ray
selection or release behavior is enabled; existing parity and recovery gates remain.
