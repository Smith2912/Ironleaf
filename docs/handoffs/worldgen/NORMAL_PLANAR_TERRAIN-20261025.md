# Selected native planar terrain inputs

This original Rust package extends accepted `fb1c0a05a1c8fdc133ec509875505d0590ddc901`
with the closed compiler-selected Y0 domain, retained semantic caches and explicit
unblended input fields. The private reference index and manifest are the standing
first reference route. The design/proposal source pins are retained in the outer
`NORMAL_NATIVE_PLANAR_TERRAIN_FINAL_PROPOSAL_ADDENDUM-20261025.json` and design
review; no reference source, JAR, assets or registry dataset enters the product.
No legal clean-room or clearance claim is made.

`NormalOverworldSlidCaves::bind_planar_terrain` validates context, integer geometry
and outer limits before its existing canonical bind. It then borrows the actual
three immutable tables and canonical state, with no new table or state construction.
The owner still has its existing Base3D; this package performs zero Base3D sampling.

Only `UnblendedCacheEnabled` is admitted. It explicitly selects absent blend alpha
and offset context overrides with caches enabled. It does not infer that condition
from a seed, save, directory, absent file or fresh-world label. Other context modes
refuse before credits are spent. Genuine integration must prove its Java context
matches. There is no default generator/session/exporter or saved-world activation.

The supplied noise kernel gains one closed `PlanarY0` frame: sizes 5/1/5, origin
chunkX*16/0/chunkZ*16, strides 4/8/4, last Y0 and inclusive Y7. The original main
5/49/5 and transposed ShiftB 5/5/1 domains retain their function bodies. Plane
index is x+5z. A completed external result samples the whole plane, then broadcasts
each value into 49 consecutive Y entries of a main frame including Y320. Main
result bounds include Y327. Supplied leaf data has no fabricated seed/phase tag;
the owner-bound result carries its actual seed, position, field and both frames.

Nine fixed cache identities persist until carrier drop: ShiftX, ShiftZ, continents,
erosion, raw ridges, offset, factor, unscaled jaggedness and actual jaggedness.
Each cache miss computes once and publishes only a complete finite plane. Every
hit or successful miss copies 25 values into its caller's destination. Folded
ridges remain local to each raw spline. No depth, raw JAGGED, fallback or full
sloped-cheese cache is invented. Shape/settings/context changes require a separate
explicit carrier; there is no generic compiler, arbitrary geometry or point cache.

Runtime alpha fallback is 1f32 and offset fallback 0f32. General offset lerp still
fills alpha, offset fallback, then raw offset spline plus its separate -.50375
constant add before endpoint selection. Factor and unscaled jaggedness use the
constant-first form: alpha, raw spline, then exact alpha1 endpoint bits; the inline
first values are 10/0 and require no first array. The existing f32 spline evaluator
and immutable tables are reused. Each axis' first callback fills a whole 25-point
coordinate array, reused only for that spline's lifetime.

ShiftA uses native planar .25/0 noise followed by f32 *4. ShiftB keeps the accepted
transposed native input and preweighted amplitude4, then maps its YPrime=X,
XPrime=Z flat order into x+5z. Shifted targets retrieve an already built sampler
once per target miss and use the retained source-correct scalar target operation
at 25 points after their whole shift arrays are ready. Plain JAGGED uses native
planar xz1500/y0 with 32 layers: 800 layer samples, 32 parameter sets, 2592 coordinate
admissions and 800 weighted additions. No scalar or smeared substitute is used.

Jaggedness samples unscaled jaggedness first, then the whole JAGGED right operand,
then half-negative and f32 product in separate complete passes. Zero left values
do not skip the right operand. The dead unscaled-lerp second buffer moves into
that later right-operand role and is overwritten completely. If unscaled is asked
for first, one charged scratch buffer persists until jaggedness needs it; it is
not a semantic cache, alias of a retained cache, or additional allocation. This
handoff keeps the design's 43 vector allocation-attempt ceiling without erasing
work or changing operand order.

Five admitted external requests reserve at most 6125 returned values. The selected
complete field set reserves 1900 layer points: at most 300 native shift samples,
800 derived shifted-target layer points and 800 native JAGGED samples. Three raw
splines reserve 75 points, 2400 visits and 275 callbacks, with eleven first-use
arrays and at most 75 folds. Volume cache work is separately bounded by 23 lookups,
nine fills and 575 copied values. Main broadcasts reserve 6125 writes, with a
further 1600 planar semantic-value visits; their combined ceiling is 7725.
Actual completed visits, cache operations and kernel work are distinct from
reservations, metadata lookups and failed-point/native upper bounds.

Logical float custody includes nine cache planes (900B), five issued main outputs
(24500B), and eleven scratch plane roles (1100B), totaling 26500B. Issued outputs
stay conservatively charged until provider drop. Canonical allocation-attempt
ledger: nine caches, five main outputs, five Slice inputs, eleven spline-coordinate
arrays, six shifted-input arrays, four lerp arrays, and three leaf staging results
=43. The moved unscaled temporary supplies the native product right array.
No per-point heap allocation occurs. On terminal failure automatically dropped
active temporaries may remain conservatively charged; no further work is allowed.

The exact sizeof-derived metadata upper H includes the entire bound carrier
(including its spare Option), nine pending cache-vector handles, eleven scratch
handles, a native lattice staging object and five output handles. Existing owner
and cold-construction terms reuse the private layout-derived accepted plan, not
padding estimates. Checked logical residency is O+H+max(cold staging,26500+1280
coefficient scratch). Build-derived H/O/staging values are unobserved until an
admitted test prints them. Allocator spare capacity/bookkeeping, arbitrary caller
copies, compiler-generated call stack and process RSS are excluded explicitly.

Any first failure poisons the carrier, publishes no incomplete result or cache,
and leaves completed prior outputs immutable. Later refusal changes no counters.
Completed canonical bind/per-key transactions are not refunded. There is no
automatic retry or wider cap. Zero-credit sampler hits validate layer counts,
canonical state identity and credit/cache bookends. Public point/foreign-context
admission is absent. Private fault injection is synthetic, not a claim that a
malformed canonical sampler was observed.

Exactly two private cases and two integration cases are authored. Private order,
signed-zero/half-subnormal, eager-input and broadcast fixtures use two toy contexts.
The bounds/custody case uses 30 attempts: one baseline, 24 cap variants, four
faults, and one warm/terminal context. The last requests unscaled before jaggedness,
checks complete right-buffer overwrite, unchanged retained unscaled cache and
prior output, then warm-hit/no-new-work and terminal refusal. Total 32 attempts,
at most 2400 synthetic spline points/76800 visits/8800 callbacks, zero actual
Perlin calls. Each context builds at most two tiny original cores (7 curves/14
knots combined) and one bounded 256-event trace of eight-byte events; fixture
logical payload/metadata is guarded at 128KiB. Output/hash container metadata,
one 24-float malformed-destination fixture and one saved 25-float plane are counted.

Canonical projection uses seeds 0, -42 and i64::MIN at (-1,-1) and (0,0), six actual
carriers and six expected decompositions. Expected values assemble accepted leaf
kernels, shifted target samplers, old public tables and outside helpers; they do
not call the new whole carrier. A fourth actual owner supplies two complete custody
fieldsets and four edge binds without sampling. Maximum real layer-point work is
14*1900=26600 per profile, 53200 for both. Four actual owners construct 160 Base3D
Perlins with zero Base3D point samples; normal construction upper is 5888 plus
three expected five-key states' 210=6098. Nine old public table builders are explicit.
Expected state construction uses five resource hashes and existing construction
ceilings; production budgets are unchanged. Test auxiliary logical bounds are
guarded at 2MiB, including expected owner/table state and prior independent outputs.

The exact filter is `normal_planar_terrain`, selecting `--lib --test
normal_planar_terrain`, locked/offline/j1/testthreads1. Each profile expects two
new private passes with fourteen old private cases filtered, then two integration
passes with none filtered. Eight affected Rust files' format, strict world
all-targets, debug and optimized checks require separate ROOT allocation.
Source handoff status: unformatted, uncompiled, untested. No check is claimed here.

Genuine coverage remains unchanged: V19 old-generator origin diagnostic, 98304
cells, 48187 name mismatches, 50117 unqualified and zero certified equal. There is
no independent Java float oracle or new chunk pair for these planar inputs.
Full native sloped-cheese, caves, blending, interpolation, materials, features,
structures, dimensions and actual playable generation remain unfinished. Source,
compilation and synthetic/internal delegation tests cannot establish 1:1 parity.
