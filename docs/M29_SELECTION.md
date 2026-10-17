# M29 original exact block selection

`block_selection` implements a small original fixed-tick segment/box query. It
imports no game collision/selection data and claims no vanilla shape, eye height,
reach, camera, ray-tracing or physics compatibility. One local cell is 1024 ticks;
the supplied `BlockPos` origin always denotes its cell center, +512 ticks on every
axis. `DeltaTicks { x, y, z }` supplies signed i32 displacement from that center.

## Private shape ownership

`ShapeCatalog::new(&[ShapeEntry { state, boxes }], CatalogLimits)` validates the
entire borrowed input before fallibly copying it into private owned vectors.
`LocalBox { min: [u16; 3], max: [u16; 3] }` uses X,Y,Z arrays; each axis requires
0 <= min < max <= 1024. Catalog limits are at most 256 distinct opaque states and
32 boxes per state. Smaller caller limits apply independently; zero limits and
empty input are valid. Duplicate states reject, while overlapping or identical
boxes within one state are allowed and keep their physical input order.

An explicit state with zero boxes means pass-through. A missing state mapping is
an error, never inferred air or a default shape. `shapes(state)` grants readonly
slice access. `max_boxes_per_state()` is the largest actual validated box count,
including zero for a wholly empty catalog, rather than the configured upper cap.
Private fields and immutable owned boxes prevent later caller mutation or bypass
of constructor validation. There are no registry IDs or material meanings.

## Query, closed candidates and credits

`select(&impl BlockWorld, &ShapeCatalog, BlockPos, DeltaTicks, SelectionLimits,
&mut SelectionCredits)` returns `Result<Option<SelectionHit>, SelectionError>`.
`select_resident(&WorldSession, ...)` supplies the resident-only adapter. Selection
calls only `block`; it never invokes `set_block`. The private adapter rejects any
write with Unavailable and resident queries never load or read the host.

`SelectionLimits` independently caps `maximum_candidate_cells` (hard maximum 4096)
and `maximum_abs_delta_ticks` (hard maximum 65536). Configured limits above either
hard maximum are invalid. Zero delta rejects; each nonzero query's per-axis absolute
delta must fit the caller cap. Zero policy caps remain valid configurations that
reject nonzero queries or their candidate volume.

Origin/end coordinates use i64 world ticks. The conservative axis range is the
inclusive floor(minimum_ticks/1024) through floor(maximum_ticks/1024), with the lower
cell decremented when the minimum lies exactly on a grid boundary. Euclidean floor
handles negative ticks. This includes both cells whose closed faces touch a boundary.
All candidate endpoints must remain representable signed i32 cell coordinates;
touching the outer signed-cell boundary can therefore reject even if the origin is
representable. Checked volume is established for all axes before any world read.

This enumerates the full closed endpoint bounding region, including cells that the
segment itself may not intersect. Before reads it checks and spends the entire
`cells = volume`, `boxes = volume * catalog.max_boxes_per_state()` allowance.
`SelectionCredits { cells, boxes }` is caller-owned. Policy/coordinate/volume/work
preflight errors preserve both credits. An admitted query receives no refund for
empty shapes, fewer actual boxes, an early hit or a later unknown cell/mapping.

Enumeration is X,Y,Z lexicographic. A successful query reads every candidate cell,
including after finding a hit. The first world error returns its position/error;
the first unmapped state rejects. Both failures reject the whole selection even
when an earlier candidate hit. It never selects through unknown data. An admitted
query can stop on its first error, but its conservative credits remain spent.
An empty mapped region can return None; mapped solid boxes do not alone guarantee
intersection with the finite segment.

## Exact intersections and tie policy

Each closed box uses rational slab entry/exit times, clipped to the inclusive
segment [0,1]. Zero displacement on an axis accepts only when the origin coordinate
lies inside that closed slab. Nonzero axes keep positive denominators and compare
signed i64 numerators with i128 cross products. No floating point, epsilon,
approximation, interpolation or numeric normalization of game data is involved.

`SelectionHit` contains `position`, `state`, physical `box_index`, `face: Option<Face>`
and `fraction: HitFraction`. Its private fraction has readonly u64 `numerator()`
and `denominator()` getters. It is reduced by greatest common divisor, with positive
denominator and canonical zero 0/1. The values describe exact segment parameter t,
not Euclidean distance or a timestamp.

Nearest hits win; exact distance ties retain lexicographically earlier cells, then
earlier catalog box indices. Entry-face ties choose X before Y before Z. Positive
axis travel enters NegativeX/Y/Z faces; negative travel enters PositiveX/Y/Z.
An origin inclusively inside a box yields fraction zero and face None, including
an origin exactly on its face, edge or corner. A boundary-only hit at the segment's
endpoint is valid. Shapes are selected as supplied; no adjacency deduplication or
implicit merged geometry occurs.

## Numeric and work bounds

Signed i32 cell coordinates times 1024 plus the half-cell offset fit i64 (magnitude
below 2^42). Endpoints add at most 65536 ticks per axis. Validated local box offsets
are at most 1024. All slab differences therefore fit i64; denominators are positive
and at most 65536. Even the conservative cross-product bound is far inside i128.
The nonnegative clipped time numerator and denominator fit u64. No i32 absolute
value or coordinate addition is used for signed-endpoint reasoning.

At most 4096 candidate reads and 131072 box intersection attempts are reserved.
Each mapped lookup scans at most 256 catalog entries; each slab checks three axes.
Selection allocates no owned storage and performs no writes or I/O itself. Arbitrary
caller BlockWorld implementations can allocate, block or have interior side effects;
their costs are external. The known resident adapter has no implicit loads or
mutations. Bounds measure logical work, not physical allocator ceilings, latency,
cumulative repeated-call quotas or global scheduling termination.

Catalog copies use actual-count `try_reserve_exact` allocations; transient input,
private owned shapes and allocator overreservation are separate. Constructor errors
preserve borrowed input. Selection errors preserve world state only under the
readonly BlockWorld contract; this function supplies no callbacks or writer access.

## Provenance and evidence

The tick unit, catalog limits, conservative enumeration, tie policy and geometry are
independently authored original choices. No Minecraft implementation, archive,
decompiled source, registries, shape assets, extracted data or external implementation
was read or imported. Prospective independent fixtures and source reviews are
reported separately. This worker ran no compiler, tests, helper, scenario, filesystem
operation, callback, socket or runtime; no observed game selection or compatibility
claim follows from source or compile-only evidence.
