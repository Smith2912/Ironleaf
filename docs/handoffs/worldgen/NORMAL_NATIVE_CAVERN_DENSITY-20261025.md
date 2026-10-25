# Native cavern density before subtractions

Status at this source freeze: original source and four new tests authored;
unformatted, uncompiled and untested. This is not final caves, final density,
chunk generation, a Java oracle or vanilla parity.

Base: accepted `4ac23447e3a0c599de261ec9787ce510b0d78977`, tree
`71bb721cd995a360f9386e02d8170df04a504201`. Existing planar, sloped, Base3D,
noise kernel, scalar cave and interpolation qualifications are reused. Their
accepted tests are not rerun. ROOT owns integration, resources, saves and release;
the existing REA owner is the sole reviewer. No default activation is authorized.

## Selected native subtree

`NormalOverworldSlidCaves::bind_native_cavern_density` retains the accepted sloped
carrier and returns the native baseCaveDensity input to the underground inner Min.
The tagged output is
`ironleaf:overworld/native_unblended_cavern_density_pre_subtractions`.
It accepts explicit unblended/cache-enabled normal Overworld MAIN geometry only:
5x49x5, 4/8/4 strides, origin chunk*16/-64, Y-fast layout, sample Y320 and volume
inclusive Y327. Owned results expose readonly values/metadata. Callers cannot
construct one from an arbitrary array or relabel it as final density.

Each of the two requests evaluates whole volumes in this order:

1. Existing native CaveLayer at scales XZ1/Y8, copy into the root array, square,
   then separately multiply by4.
2. Existing native CaveCheese at XZ1/Y2/3, copy into a work array, add .27, clamp
   [-1,1].
3. Retained native SlopedCheese, multiply -.64 into a second work array, add1.5,
   clamp [0,.5].
4. Add sloped right into cheese left; add cheese right into layer left.

All nine f32 operator passes remain separate. Square is x*x. Clamp uses strict
lower comparison then the accepted finite Java-Math-min helper, preserving -0
at a lower bound of0. Every incoming buffer reaches a finite-guarded arithmetic
pass before a clamp. No FMA, reassociation, scalar zero shortcut or lazy branch
substitution is introduced.

The cavern root is uncached in vanilla. Both plain leaves and operators repeat
on request2. The same Sloped carrier stays live and supplies its accepted MISS/HIT
pair. No old cap, cache, work counter or constructor changes. A private Planar
helper directly looks up two fixed ResourceKeys with zero construction credits;
it never constructs a ClimateNoisePlan, recipe, Vec, table or Perlin state. A
Sloped helper forwards owned typed results only. Both old providers' work/cache
state is preserved. Extra noise work belongs to the new parent.

All context/frame/limit admission precedes old binding. Zero-credit hits require
seed agreement, exactly23 existing entries and expected sampler layer count.
Canonical leaf receipts validate seed/position/leaf/layout/geometry/length and
actual NormalCornerWork. Any sampling, allocation, scope, numeric or budget error
poisons the outer carrier. No partial result is published, no budget is refunded,
and prior outputs survive. Later refusals change no counters or source state.
Failed delegated sampling keeps a whole leaf/nested work upper separately from
completed work; unknown completion is never invented.

## Work and storage census

N=1225, Nbytes=4900. Two outputs2450, four plain leaves and two Sloped calls.
Layer has2 retained native layers and2450 layer-points; Cheese has14 and17150.
Per context extra native work39200, parameter sets32, coordinate admissions117792,
weighted additions39200. Nested upper50900 is charged once: first request70500,
second19600, whole90100. Nine operator passes/request produce22050 visits;
two explicit leaf copies/request produce4900 more, outer semantic26950. Nested
semantic11025 remains separate, whole upper37975. Root arrays are returned
outputs, with no publication copy.

Fresh float vector attempt upper55 = old nested45 + root2 + cheese2 + sloped2 +
plain leaf4. Failed attempts remain counted. Fixed coefficient scratch1280 is
not a Vec. The conservative payload65880 retains old40100 plus two caller roots,
two work arrays, one active leaf and coefficient scratch. Dropped nested outputs
do not refund issued charges. Cold36608 is a disjoint phase, not added to peak.

Owner O remains654304. H is checked oldSlopedH minus the old embedded Bound,
plus the new Bound embedding it once, two result handles, two Vec work handles,
one lattice, one nested-result handle and two canonical leaf receipts. All other
old conservative terms remain. H<=32768; R=O+H+max(36608,65880)<=752952. Exact
sizeof H/R await separately admitted builds. These are logical terms, not RSS,
allocator capacity or compiler stack measurements.

Twelve limits bound requests, returned values, leaf/Sloped calls, leaf/whole
layers, operators, semantic work, vector attempts, float payload, metadata and
whole logical resident size. Request reservations precede sampling/allocation.

## Authored tests and provenance

Exactly two new private and two new integration tests are selected in debug and
optimized profiles. Eighteen old library tests are filtered; no old case runs.
Private context upper34: two numeric, one baseline, 24 zero/one-less cap variants,
six faults and one warm-terminal. These use explicit SyntheticOperators with
zero actual RNG/Perlin/table constructors. Stage traces are <=64 repr(C)8-byte
events, not per-point logs. The metadata sizeof guard is8192; conservative private
auxiliary117152<131072. Private output upper83300 and semantic upper916300.

Canonical cases use seeds0,-42,i64MIN at (-1,-1)/(0,0), plus two independent
contexts on a fourth owner, prior result custody, invalid preflight, and four
integer-edge binds without sampling. Six expected decompositions use the same
warm actual owner for accepted Sloped, after dropping the actual Cavern carrier.
A separate test-only two-key state per seed uses existing public recipe and
native sampler APIs. Its expected arrays use literal ordered operators and a
separate finite clamp expression; no new parent engine or scalar point sampler
forms expected values. This is internal component evidence, not Java output.

Eight actual parent contexts yield16 outputs; six expected contexts give14
nested Sloped fields total. Per-profile real layer upper1261400 =712600 nested
+548800 additional leaves; both profiles2522800. Actual normal Perlin upper5888
+48 test-only =5936. Base Perlin160, all from four actual owners; no extra expected
terrain/table/Base owner. Existing constructor credits/caps remain unchanged;
warm binds/cache reads use zero WorkCredits.

Canonical auxiliary guard includes conservative R752952 + expected two-key owner
bounded by oldO654304 +16Nfloat78400 +32768 metadata =1518424<2097152. The expected
array live phase holds actual result2, expected Sloped result2, at most root/
cheese/right work3 and one active leaf, with older expected arrays explicitly
dropped; retained child-issued storage remains separately charged. Custody case
holds at most prior2/current2 root arrays plus parent working payload/metadata.

## Reference and downstream boundary

Relevant retained Minecraft26.3/protocol777 source was studied via the existing
private index/manifest before diagnosis. No new download, decompile, Java run,
reference copy/import or third-party server implementation was used.

Finite facts: NoiseRouterData SHA4685165d, lines231-243 supplies this subtree;
NoiseFunction ea998a47,60-85 supplies active axes/native noise fill;
UnaryFunction05b148a5,164-178 supplies square; BinaryFunctionfd2c0f52,391-425
supplies left-before-right whole Add; ClampFunction2a1f3661,58-69 and
Mth9fb5c751,104-106/646-648 supply clamp/square. Full hashes, paths, spans and
ordinary-file bookends are in the immutable outer proposal ba350dee and census.
No reference bodies are included here.

Missing native rarity-scaled 2D/3D spaghetti, entrances/roughness/pillars and
guarded Min/Max/cutoff remain required before full cave choice. Native
RangeChoice evaluates whole in-range branch, then selector, then whole out-range
branch before merge; the accepted lazy scalar cave path cannot substitute.
At least three Sloped consumers in full caves exceed the current two-request
public contract and require a separately reviewed future cache-consumer facade.
This package neither raises that cap nor designs/activates that facade.

Only complete caves can feed slides, blendDensity/*.64, typed native corner
interpolation, squeeze, noodles/beardifier and real aquifer/material/biome/
surface/ore/feature/structure generation. Existing supplied-corner interpolation,
partial scalar density materialization, session staging, chunk draft and export
boundaries are reusable contracts, not complete generation. Default FlatSpec
playable/SMP paths and saved worlds remain intact.

No new genuine comparison is established. Once the actual source-bound chunk
route exists, first reuse valid retained V19 seed0 origin evidence with matching
settings/domains. Historical86017 counts48187 mismatches/50117 unqualified are
not retagged as this candidate. Missing fixture domains stay unqualified. No
reference capture/VM/provider/save/auth/merge/deployment authority follows.
