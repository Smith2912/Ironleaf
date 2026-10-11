# M35 original whole-segment body sweep

`inspect_body_sweep` inspects a readonly resident WorldSession, immutable
ShapeCatalog and directly supplied body-box slice. The slice is independently
validated: at most eight boxes, every axis min < max, offsets within inclusive
-65536..65536 ticks. Offsets are relative to the supplied start cell corner;
1024 ticks form one cell. Duplicate boxes are allowed and charged separately.
Missing actor-to-body mappings are checked by the connected trusted wrapper;
this pure API never assumes a body for an actor.

MotionDelta is an integer-cell whole translation, continuously traversed as one
segment. Its Manhattan distance must fit the caller limit and hard 64-cell cap.
The end position uses checked i32 additions. Zero movement is valid and still
checks starting overlap; there is no sliding, axis traversal, clipping, accepted
partial movement, stepping, gravity, callback, mutation, I/O or allocation here.

The conservative candidate region is the bounding box enclosing all body boxes
at start and end. Blocks includes contact cells at both closed extents, decrementing
the lower cell when its extent lies on a grid boundary. Allows uses half-open
spatial extents: floor(min/1024) through floor((max-1)/1024). A union envelope can
include gaps that no body crosses; all included cells still require resident and
shape evidence. Signed Euclidean division handles negative boundaries. Global
corner multiplication and offset addition are checked i64 operations; conversion
of the candidate-cell bounds to i32 is checked separately. Geometries extending
outside the representable cell range fail before queries, even with zero motion.

`SweepLimits` independently bounds distance, candidate cells (hard 4096) and
comparison pairs (hard 262144). Conservative pair allowance is candidate volume
times body-box count times the ShapeCatalog's actual maximum boxes per state.
Checked products and all policy/credit preflight precede queries. `SweepCredits`
charges candidate volume plus two cells for start/end anchors, and the full pair
allowance, with no refund after acceptance, including unavailable/missing/blocked
errors. Candidate limits exclude the two anchors. Empty body is explicit
nonblocking geometry with zero candidates/pairs, but still requires both anchor
residencies and two cell credits. Anchor states need not be catalog-mapped unless
their cell also belongs to the candidate region.

After charging, start and end residency are checked. A complete lexicographic
x/y/z candidate scan requires every resident cell and mapped state before collision
inspection begins. A second bounded scan inspects geometry and finds the earliest
hit. Unknown evidence is not bypassed by a nearer known obstacle. The immutable
resident borrow makes the two scans observe the same session. Cell credits are a
logical region/anchor allowance, not the actual two-pass read count, catalog-search
cost, instruction budget, wall-clock deadline or physical-memory ceiling.

Each moving AABB versus fixed shape yields axis interval bounds for its translated
min/max. Exact signed rational times have positive denominators and are compared
using i128 cross-products, then clipped to [0,1]. Blocks uses inclusive intervals,
including starting contact and isolated endpoint/corner contact. Allows requires
strict positive spatial overlap on stationary axes and a positive-length shared
time interval; endpoint-only or isolated edge/corner touch does not block. Its
reported time is the exact entry infimum: that boundary itself can be touching,
not already positively overlapping. It is not an allowed clipped movement or a
claimed physical impact time. Zero-motion starting positive overlap is blocked.

i32 cell corners plus bounded offsets fit i64; differences are below 2^43 ticks
and moving denominators at most 65536 ticks. Their cross-products fit i128. Valid
clipped times are nonnegative and at most one, converted to a reduced immutable
`SweepFraction` with numerator/denominator getters. `SweepHit` exposes position,
body_box, world_box and time. Earliest exact time wins; ties retain lexicographic
cell, then body-box index, then world-box index. No normal is reported.

Any hit returns `SweepError::Blocked` and denies the whole move. Success returns
start/end, the observed world step and process-local world owner, charged_cells
and pair allowance. These are readonly observations, not authority or a durable
reservation. The connected wrapper must recheck current binding/actor/world
evidence and stage actor position before its explicit infallible commit.
This sweep compares only the moving body against mapped world shapes; other actor
bodies do not participate in M35. Geometry and opaque states remain original host
policy; no imported game data,
vanilla body/physics semantics or authenticated gameplay is claimed. Worker
evidence is source-only; no compiler, test, helper or runtime was executed.
