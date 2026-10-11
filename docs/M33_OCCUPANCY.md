# M33 original occupancy gate

`BodyCatalog` privately owns fallibly copied host-supplied geometry keyed by the
full process-local `ActorHandle`. A catalog has at most 256 distinct entries and
eight boxes per actor. `BodyBox` uses signed integer ticks relative to the actor's
cell corner, with 1024 ticks per cell. Each axis requires min < max and offsets
within -65536 through +65536 inclusive. Zero configured limits and explicit empty
box lists are valid; duplicate actor entries, degenerate boxes and out-of-range
offsets are rejected before copying. Duplicate boxes within one entry are allowed
and conservatively consume comparisons. Immutable getters provide no mutation seam.

`inspect_occupancy` receives readonly Actors, a BodyCatalog, the same immutable
ShapeCatalog, target cell, opaque replacement state and explicit TouchPolicy.
Replacement boxes use existing unsigned local cell-corner ticks. `Blocks` rejects
positive overlap and any face/edge/corner contact: every axis uses inclusive
interval comparison. `Allows` rejects only positive-volume intersection: every
axis uses strict comparison. This original policy includes the placing actor;
there is no implicit exclusion, radius, float rounding or player-body guess.

The physical actor slot count, including vacant/exhausted slots, must fit the
caller allowance and hard 4096 bound; live actors must not exceed 256. The
conservative pair charge is live count times the body's actual catalog maximum
box count times the replacement box count. Checked multiplication must fit both
the caller limit and hard 65536 bound. Catalog maxima are actual validated entries,
not configured upper capacity. The entire physical-slot and comparison allowance
is checked before it is deducted from `OccupancyCredits`. Limit/credit/missing
replacement-shape preflight errors spend nothing. After deduction, actor mapping,
view, coordinate or blocked-body errors retain the charge; success does not refund
unused comparison allowance.

Every live actor must have an explicit body mapping, even when replacement boxes
are empty. A first complete physical-slot scan validates mapping before collision
inspection so a later missing mapping is not hidden by an earlier blocking body.
An empty body list explicitly contributes no overlap. Missing replacement shapes
fail closed; an explicit empty replacement shape contributes no overlap but still
requires all live actor mappings. Stale catalog entries for retired actors are
ignored; a reused/restored handle requires a new exact mapping. Mappings are host
policy and neither authenticate identity nor authorize actor actions.

All positions, including i32 extrema and negative cells, are converted with
checked i64 multiplication by 1024 and checked offset addition. Their bounds are
well within i64; the typed overflow path remains explicit. No floating point,
heap allocation, arbitrary callback, actor/world mutation, load, checkpoint or
filesystem operation occurs during inspection. There are at most two physical
slot scans, bounded linear catalog searches, up to eight body coordinate
constructions per live actor and the charged worst-case pair comparisons.
`slots` and `box_pairs` are logical scan/pair quotas, not syscall counts, physical
memory ceilings, wall-clock deadlines or a complete instruction counter.

Success returns `OccupancyReport` with the observed aggregate actor change
revision, physical inspected-slot count and charged pair allowance. It is a
readonly observation, not a reservation or permission to mutate later. Connected
placement must reject stale actor/world sequence observations and reinspect before
M31 private staging. Body geometry and replacement policy are host-owned inputs;
no vanilla shapes, collision mechanics, registry IDs or game save formats are
claimed. The source was independently authored without external implementations
or game data. No compiler, tests, geometry helper, callback or runtime was executed
by the world worker.
