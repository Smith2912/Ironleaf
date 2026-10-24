# Native terrain coordinate volumes

Original Ironleaf Rust implementing one closed input connection on accepted base
`967e3c7fa759a3566104afd07dc42de26836a81a`, tree
`44f4e7e7715199bf44919b390cf048491a63683c`. ROOT source admission is
`NORMAL_CORNER_COORDINATES_ROOT_SOURCE_ADMISSION-20261023.json`; original proposal
SHA167641c26fadb82de0998fa3676da1d7995769e5b7e843e8b8c2356b041bc29f,
addendum363122d6436de4f87ea03b9749670e4ab996984b2b49ded806e8effe80e75485.
No spline, full density graph, cave phase, interpolation, material/exporter or
default chunk generation is activated. No Java body, registry data, JAR, assets
or third-party implementation is included. Prior reference exposure is retained;
no legal clean-room guarantee or independent Java parity is claimed.

## Ownership and entry

Six assigned paths only: new `normal_corner_coordinates.rs`, appended native
delegates in `unadjusted_normal_sampler.rs`, appended wrapper in
`overworld_caves.rs`, one lib module export, one integration target and this doc.
The two existing module bodies remain entire unchanged prefixes. Every other
owner and product path is preserved.

`NormalOverworldSlidCaves::bind_corner_coordinates` checks geometry and productive
limits before calling the existing bind route. Its existing23-key state and
same-seed Base3D are reused; no second product noise owner, sampler clone or
constructor path. Existing accepted independent per-key transactions remain
charged if binding fails later. The new context exclusively borrows the state
for one fixed main frame and carries its binding receipt. No scalar-density
point API, arbitrary field/provider/shape input or cross-frame replacement is
exposed.

`fill_coordinate` accepts exactly Continents,Erosion,RawRidges,FoldedRidges and
returns one immutable privately constructed seed/field/frame-tagged array.
Geometry is accepted main5x49x5, originchunk16/-64,stride4/8/4,Yfast
`y+(x+z*5)*49`, includingY320, lastXZ+16, inclusiveXZ+19/Y327. Every local axis
getter is bounded. No output converts to final/interpolated density.

## Native dispatch and cache identities

Five lazy whole-volume graph entries: ShiftX,ShiftZ,Continents,Erosion,RawRidges.
Folded has no sixth cache. First target miss requires complete ShiftX before
ShiftZ, followed by target Z/X/Y sampling. Source metadata and all later owner
retrievals are zero-credit hits on the already bound state.

ShiftA delegates accepted main noise with scales(.25,0), then multiplies each
finished f32 normal sum by4. ShiftB delegates accepted preweighted raw transposed
5x5x1, then broadcasts `raw[originalX+originalZ*5]` across49Y samples; it never
multiplies by4 again. Their arithmetic/amplitude placements remain distinct.

Borrow both cached shift arrays directly. Resolve one target sampler per MISS,
hold that borrow through the whole loop, and call its unchanged scalar normal
sampler at
`[f64(worldX)*.25+f64(shiftX), f64(worldY)*0.0,
f64(worldZ)*.25+f64(shiftZ)]`. Preserve signed-zero Y and multiply/add order. The
target scalar route is source-correct inside native ShiftedXZ; scalar callbacks
do not substitute for the shift-child volumes or whole density graph.

Folded calls private ensure-target(Ridge) once, then fills one output directly
from its cached Ridge slice: `abs`, add-.6666667f32, `abs`, add-.33333334f32,
multiply-3f32. No recursive public RawRidges fill and no raw-return copy plus
second folded array. Future native spline inputs must call this context lazily
on first coordinate use and retain their own returned arrays; that later spline
connection remains unimplemented.

## Separate work ledgers

Existing bind table counts are source-bound, not newly measured inner-loop
telemetry: seven child programs317 declarations88 noise lookups, plus five-node
entry =>8 program binds322 declaration visits88 state-noise lookups. Wrapper
measures one bind call, cache count before/after and all credit-field deltas;
success cache23 and hash delta equals newly installed keys.

Postbind metadata: exactly4 zero-credit lookups admitting offset/C/E/R layer
counts6/18/8/6. Sampling: at most2 offset retrievals and3 target retrievals,
one per miss, never per point. These9 new state-noise hits are separate from
18 graph-volume lookups and88 source-bound old binding lookups. Missing owner
or unexpected layer count fails without constructing/hashing/drawing.

Native layer work uses accepted leaf counters; unchanged scalar-target layer
work is explicitly derived from actual target calls times admitted layer count.
The public work provenance distinguishes canonical native/derived work from the
private synthetic provider model. Failure in a native leaf retains a reserved
upper bound, not invented exact partial inner telemetry.

| Sequence request | Volume lookups/hits/fills | Layer points | Scalar calls | Fold/return values | Sampling-owner hits |
| --- | --- | ---: | ---: | --- | ---: |
| Folded | 3/0/3 | 14850 | 1225 | 1225/1225 | 3 |
| RawRidges | 1/1/0 | 0 | 0 | 0/1225 | 0 |
| Erosion | 3/2/1 | 9800 | 1225 | 0/1225 | 1 |
| Continents | 3/2/1 | 22050 | 1225 | 0/1225 | 1 |
| Folded | 1/1/0 | 0 | 0 | 1225/1225 | 0 |
| Total | 11/6/5 | 46700 | 3675 | 2450/6125 | 5 |

Metadata hits4 are additional; native parameter sets12, ShiftA postmultiplies1225,
ShiftB broadcast writes1225. Hard context ceilings:12 admitted requests,
18 volume lookups/5fills,46700 layer points,3675 scalar calls,14700 folded values,
14700 returned values,29400 live logical f32 bytes. A failed13th attempt poisons
before further work; all later FailedContext returns leave counters unchanged.
All counters and caps belong to this closed input context, not scalar103 visits
or a full graph work budget.

## Admission, memory and failure custody

Before binding reject geometry, maxima above hard ceilings, and productive
minima below requests1/layer14850/scalar1225/lookups3/fills3/returned1225/payload19600.
Fold allowance may be0: raw coordinates can still work. Each request preflights
its complete incremental cache/work/output/live-storage plan before lookups,
sampler retrieval, allocation or sampling. A minimum-valid context may refuse
more expensive Continents after binding; no binding-credit refund is implied.

First Folded request: rawShiftA4900+stagedShiftX4900=9800, then drop raw;
ShiftX4900+rawShiftB100+stagedShiftZ4900=9900, then drop raw; retained shifts9800+
stagedRidge4900=14700; install Ridge, then one folded output4900 =>19600. With
all five cached arrays24500, a hit/fold output4900 reaches29400. Borrowed shift
slices require no copied shift arrays. Context live payload excludes allocator/
Vec overhead, fixed stack, existing samplers and caller-retained results. Native
leaf coefficient scratch1280B is separate. Twelve retained caller outputs could
add58800B and must be budgeted by the future composition owner.

Fallible buffers are bounded; only completed finite target arrays install. A
request returns an output only after all its values complete. Earlier finished
entries and old construction charges survive late failure. Any request failure
poisons the context; dropping it is required before more work. This is original
Rust failure policy, not Java error-behavior parity. Canonical nonfinite,
allocation and unavailable-owner defensive paths are not claimed exercised by
private synthetic fault injection.

## Four exact tests and finite work

Two private unit cases under `normal_corner_coordinates::tests`:
`normal_corner_coordinates_native_axes_and_target_order` and
`normal_corner_coordinates_cache_limits_poison_trace`. Two integration cases:
`normal_corner_coordinates_canonical_three_seed_values` and
`normal_corner_coordinates_delegates_and_shared_owner_custody`.

One Cargo/profile selects `--lib --test normal_corner_coordinates` with unique
filter `normal_corner_coordinates`, `--test-threads=1 --nocapture`; optimized adds
`--release`. Expect library2pass/10oldfiltered and integration2pass/0filtered,
zero ignored/failed/measured and exactly the four named new cases. No old test
executes. Do not reuse a global4pass/0filtered parser. Before check admission bind
the10-case old source census and exact selected binaries to frozen source.

Private fixture1: one context, one Continents request,1225 target callbacks,
two raw callbacks,29550 modeled points. Literal subnormal ShiftA bits1->4 and
raw ShiftB bits4->4, nonconstant transpose/broadcast and exact world/target bits
are independent authored connection expectations. Fixture2: at most20 contexts/
attempts (baseline1, one-less/zero16, request13 case1, late failure1, unavailable
metadata1), at most73500 scalar callbacks/40 raw callbacks/934000 modeled points.
It pins the table above, all eight caps and fold0 allowance, late ninth target
failure, completed-cache retention and poisoning. Expected fold threshold bits
include both zero signs. Unit fixtures execute ZERO Perlin/RNG calls. Per-live
trace <=3675 triples of u64 bits88200B, with context/output/raw data <=122600
logical bytes, excluding allocator/metadata. Traces/results drop between fixtures.

Canonical case1: three seeds[0,-42,i64MIN] times frames[(-1,-1),(0,0),(1,-2)],
nine contexts, fixed five-field sequence. Reuse one actual23-key owner per seed;
test-only four-key expected states compose accepted native shifts, unchanged
scalar targets and independent index/fold equations, never the new context.
Expected Ridge1225 is computed once/frame and retained; C/E are computed directly
during comparison. Expected raw shift arrays5000B plus Ridge4900B are additional
test storage outside the component cap, and drop per frame. One49-element
diagonal witness is retained per seed. Outputs compare/drop per call. New420300+
expected420300=840600 real Perlin evaluations/profile.

Canonical case2: one warmed seed-42 owner, five-field context46700 points,
12Ridge-hit context14850, four accepted integer-edge no-fill contexts and four
outside-frame prebind refusals, then old supplied versus wrapper explicit
one-octave/two-layer main/rawShiftB comparisons5000 points. Total66550/profile.
The real owner/credits/Base3D stay intact across zero-credit reuse.

Both canonical cases total<=907150 actual/derived real Perlin point evaluations/
profile (1814300 both); synthetic modeled work<=963550/profile stays separate.
Four actual SlidCaves owners and three expected four-key states/profile; normal
Perlin constructor upper6002 plus Base3D160. Each state reuses existing fixture
credits parent512/child131072/named1024 and resource23 or4; each Base3D root2/
hash1/terrain100000. No adaptive search, credit increase or baseline test rerun.
These are source bounds and expected assertions, not executed results.

## Reference and actual status

Reuse completed `NORMAL_BULK_INPUT_GAP_STUDY-20261023.json`21280B/SHA
fa9eabc5266258857a6dc2d07e4de4fea021fc808e283c7e72d37eacfd34c80f;
its scalar-only native-leaf gaps were subsequently closed by d483/967.
Selected retained NoiseRouterData87-101 (SHA
4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470)
pins five explicit caches/no Folded cache. Reuse its recorded NoiseFunction96-118,
ShiftNoiseFunction44-89/112-156, SamplerContext61-104, CacheFunction1-40,
DensityFunctionCompiler44-86 and SplineFunction75-119/168-194 facts. No new
reference execution/download/upload or broad rediscovery.

At source authoring: format/compiler/lint/tests/independent source review NOT RUN.
Separate ROOT allocation is required before each finite native qualification.
Preserve raw failures and stop at first required failing gate.

Genuine coverage remains old V19 seed0 origin98304 cells:48187 canonical-name
mismatches,50117 semantically unqualified,0 certified equal. No current corner
or new normal chunk comparison/biome-heightmap-metadata matrix. Authored,
synthetic and same-component delegation evidence do not prove vanilla parity.
Remaining ordered dependencies: native spline first-use volumes, native
sloped-cheese/cave operators/caches, slid*.64 fresh-blend phase/interpolation,
post-density/material path, actual exporter and source-bound genuine matrix.
This package does not authorize capture, runtime, save, deployment or SMP action.

## R1 source-only successor

Frozen55381 was reviewed before execution; its four check gates remain UNRUN,
not failed runtime tests. The sealed review found one endpoint-admission error
in four new production/fixture formula sites. This successor includes the
unchanged accepted leaf contract `6*L+3*N*L`: six endpoint-preflight admissions
per layer before three per-point admissions. Literal independent assertions on
existing results pin L6 main22086/raw486 and L2 main7362/raw162; the private model
has separate literal checks. Endpoint admissions are not Perlin samples, so
46700/context and907150realPerlin/profile stay unchanged. No telemetry/API field,
extra sample call/case, accepted leaf edit, cap weakening or old test rerun.
Source repair admission: `NORMAL_CORNER_COORDINATES_R1_ROOT_SUCCESSOR_ADMISSION-20261023.json`.
Formatting, compiler and tests for this successor remain NOT RUN until separately
admitted. Original source, review finding and preparation/formatter records are
preserved.
