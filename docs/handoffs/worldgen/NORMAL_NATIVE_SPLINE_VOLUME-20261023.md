# Borrowed native spline volumes

This original Rust section adds raw offset, factor and unscaled jaggedness spline
volumes to the existing normal Overworld owner. It is based on accepted source
`79e92bb5468ae6abffae0f6933213682c4301094`. The owner borrows its three immutable
tables from the existing first underground program; it never rebuilds, clones or
imports tables. The existing native coordinate context supplies every coordinate.

The entry point is `NormalOverworldSlidCaves::bind_native_spline_volumes`.
It validates frame and caller limits before binding, measures the existing
canonical bind's credits/cache effects, then splits the immutable table borrow
from the mutable random state. Each provider admits at most one output per field.
An output carries seed, position, raw field and frame and exposes immutable values.
The frame is 5 by 49 by 5, Y fastest, with steps 4/8/4 and a final Y corner of 320.
The reported inclusive extent includes the last sampling cell, through Y327.

Within each output, the existing ordered f32 spline evaluator visits points in
flat buffer order. A coordinate's first callback fills its entire native volume;
that field's local array stays available until the output finishes. The folded
ridges array is local to each spline and is not promoted to the coordinate graph
cache. Offset uses three axes; shape splines can use four. The implementation
explicitly maps raw and folded axes to their different existing enum indices.
No outside offset bias, depth, amplification, jaggedness multiplication, density
slide, interpolation or block/material operation is included in these raw values.

Limits reserve a full field before work: 1225 output values, 39200 visits and
three or four callbacks per point. All three fields reserve at most 3675 values,
117600 visits, 13475 callbacks and eleven whole-coordinate requests. The accepted
context retains its existing 46700 layer-point ceiling and twelve-request limit;
this provider needs at most eleven. Actual completed points, successful visits,
callbacks and fills are recorded separately from reservations. A failed active
point retains an upper bound of 32 visits rather than invented partial telemetry.
Any failure poisons the provider; later refusals do no work. A failed output does
not escape. Earlier immutable outputs remain valid and stay charged conservatively.

For B=4900 bytes, c current axes and p earlier outputs, peak logical float payload
is (6+c+p)B, at most 58800 bytes. Local coordinate arrays drop before the next
field. At most 21 float-vector allocations comprise three outputs, seven accepted
context allocations and eleven moved coordinate results; there is no per-point
heap allocation. Caller copies, allocator metadata/spare capacity and stack/RSS
are outside this logical payload accounting.

The residency plan derives sizes in their owning modules. T is the private
Curve/Knot payload for 78 curves and 392 knots. E is exact `size_of::<NoiseEntry>()`,
not a padding estimate. Existing owner payload is its inline size plus 23E,
40 blended layers, 322 density nodes and eight table-set upper bounds. Add provider,
four local optional handles and three issued output handles, then the larger of
cold construction staging and the float payload. Checked arithmetic guards the
plan. Runtime build sizes remain unobserved until the admitted tests print them.

Exactly four new cases are proposed in debug and optimized profiles:

- Private lazy-order/signed-zero fixture uses the existing core and an explicit
  four-axis shape toy: 8820 visits, 4165 callbacks, four arrays and 2458 trace events.
- Private bounds/custody case covers one-less/zero values for all seven caps,
  duplicate poisoning, a fifth-request failure, invalid buffer length and retained
  output custody. Synthetic fixtures perform no Perlin or RNG sampling and bound
  their trace to 7372 events and logical fixture payload to 128 KiB.
- Canonical delegation checks seeds 0, -42 and i64::MIN at frames (-1,-1) and
  (0,0). Expected values use accepted coordinates and the old public spline
  samplers. This is an internal delegation check, not an independent Java oracle.
- Binding custody checks cold preflight rejection, warm reuse, four integer edge
  frames without sampling, immutable output tags and separate outside offset bias.

Selection is the exact `normal_spline_volume` filter with `--lib --test
normal_spline_volume`, one test thread, locked/offline/j1. Each profile must report
two new library passes with twelve old cases filtered, then two integration passes
with zero filtered. No accepted old cases are rerun. Per profile static upper
bounds are 653800 real Perlin evaluations, 49000 canonical spline points, 1568000
canonical visits, 178850 canonical callbacks, 63700 synthetic points, 2038400
synthetic visits, 233975 synthetic callbacks and 191 synthetic axis requests.
These are static bounds, not measured results.

The exclusive package has nine Rust paths and this document. The new production
helpers in normal_corner_coordinates and overworld_underground precede their old
test modules under ROOT's placement exception; all accepted bodies are preserved.
Other existing source additions are append-only, except the single module export.

Reference provenance is the retained private Minecraft Java 26.3/protocol777
index/manifest, SplineFunction.java SHA256
`2fb1a8eeb4a3c278f8c86acb7cdc034fdd3c7400fd882fb94a7dec9cff13e09d`,
bounded spans 75-119 and 168-194, plus previously admitted table/math facts. Its
first-use whole-coordinate cache and output traversal inform this original seam.
No Java body, JAR, assets or registry dataset enters the product/build/runtime.
This is no legal clean-room or clearance claim.

Status at source handoff: unformatted, uncompiled and untested; separate ROOT
format/check admission is required. Existing genuine V19 evidence remains the old
generator's seed0 origin diagnostic: 98304 cells, 48187 canonical-name mismatches,
50117 semantically unqualified and zero certified equal. There is no genuine Java
float oracle or new chunk comparison for this provider. Biome/heightmap/metadata,
adjacent/negative/structure/dimension parity and actual full chunk integration
remain unfinished. No default generator, save, client, VM, reference capture,
publication, merge or deployment is changed by this package.
