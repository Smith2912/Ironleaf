# Normal Overworld unblended terrain offset and depth

This original production component adds the fixed normal terrain-offset spline
and the resulting unblended offset/depth fields to the existing density program.
It is based on accepted `1313a076870d2acf09e54dd5b247f42ad26c71dc`, with the
qualified noise/router and base3D stages reused. The isolated branch is
`codex/terrain-offset-depth-20261023` in `terrain-offset-depth-candidate`.

The selected source has normal=false amplified behavior, no historical blending,
and no large-biome selection. The two public names explicitly say unblended:
`ironleaf:overworld/unblended_offset` and
`ironleaf:overworld/unblended_depth`. This does not select a vanilla final-density
router or change the server's default generator.

## Production path and bounds

`NormalTerrainOffsetSpline` constructs one immutable flat topological tree from
the selected normal construction facts. Four erosion bands contain mountain,
plateau, plain, hill and swamp curves beneath the continental root. Construction
uses bounded fallible reserves for41 curves and256 knots. Children precede their
parents, knots are finite and strictly ordered, and the maximum value-tree
depth is5. This is a fixed selected component, not an arbitrary spline registry
or a general density framework. No reference source, JAR, asset or extracted
registry is copied into the product.

Sampling performs no heap allocation and does not build or mutate a noise cache.
Its point-local three-coordinate cache reads continents, erosion and **folded**
ridges only on demand. Ocean branches can avoid erosion/ridges entirely. The
binary interval search selects the right interval on equal knots; an interior
interval evaluates both selected children, even at t=0. Zero-derivative endpoint
extrapolation returns the child directly. Other extrapolation and the Hermite
correction preserve the selected float operation order. Finite selected inputs,
outputs, recursion depth and at most32 value visits are guarded. These bounded
Rust failure policies are not claims about Java exception or process budgets.

`DensityNode::NormalTerrainOffset` maps each demanded spline coordinate to the
existing density graph memo. It uses a fixed tree created at program admission
only when the node is present. Existing programs without this node do not incur
that allocation. Callback errors retain their original density cause. The new
node does not increase the existing64-node program limit; its internal fixed
spline has its own bounded work/depth accounting.

The selected 26.3 seam is **float32 throughout**. Its density compiler specializes
a constant-left addition into a ConstAddSampler. Accordingly the new node first
samples the spline and computes `spline_f32 + (-0.50375_f32)`. Depth computes the
existing YGradient(-64,320,1.5,-1.5) first, then adds offset as f32. No f64 decimal
constant or widen/add/narrow bridge is introduced. Controlled spline=.5 yields
`bb75c300`; double-decimal addition then narrowing would yield `bb75c28f`. This
is an authored seam fixture, not a claim that any real noise point sampled .5.

The accepted eight-node router table is extracted internally unchanged for
reuse. `normal_terrain_program` appends the fixed offset node at8, existing
YGradient at9, and Add(gradient,offset) at10. Offset selects root8, depth root10.
Existing six router roots and noise parameter preparation remain intact.
`NormalOverworldTerrain` owns the same six definitions and the two eleven-node
programs. Binding retains existing independent per-key transactions: successful
cache entries remain charged if a later key fails. Sampling uses existing
zero-credit cache hits. There is no global factory/cache change or refund.

The production integration uses existing
`generate_density_session_chunk`; no new probe-only producer or integration API
was added. The focused integration case stages signed adjacent partial chunks
through the real WorldSession custody path, forces the right chunk to exhaust
its node budget during its last point, and checks preservation of the left
resident and absence of a partial right resident. A later valid attempt installs
the expected staged snapshot. Owned temporary host records remain unpersisted.
Using this depth sign as an explicit partial stage is synthetic connectivity
evidence; it is not vanilla final terrain.

## Retained reference facts

The current reference index/manifest and coordination ledger were read before
this work. Selected ordinary files below were hash-checked before bounded spans
and bookended afterward. All paths are relative to the retained private26.3
`net/minecraft/` tree. No new execution, download or decompilation occurred.

| File | SHA256 | Relevant spans/facts |
| --- | --- | --- |
| `data/worldgen/TerrainProvider.java` | `8210e8d95db11b9b6dde7f976a6c5c9a7423ec2df6db9ccc07bd20c5e82073c4` | 27–34,114–203: normal identity transform, four bands, fixed knot/derivative construction. |
| `util/CubicSpline.java` | `f964358097736bf57fcbb1b726ab7bf6d9e1c1de1fb78e5dedf6d25a499550d4` | 247–297,436–463: zero-slope extrapolation, strict interval search, ordered Hermite evaluation and knot admission. |
| `world/level/levelgen/NoiseRouterData.java` | `4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470` | 129–151: folded ridge coordinate, float offset literal, gradient-first depth composition. |
| `world/level/levelgen/densityfunction/op/SplineFunction.java` | `2fb1a8eeb4a3c278f8c86acb7cdc034fdd3c7400fd882fb94a7dec9cff13e09d` | 117–118,144–164,212–218: scalar float result and lazy coordinate memo. |
| `world/level/levelgen/densityfunction/DensityFunctions.java` | `8800f71812ca6039e33abba9bc88834a2e93a0d117b13ae72f65e2eca6ba4752` | 160–161,278–279: float constant and Add construction. |
| `world/level/levelgen/densityfunction/generator/ConstantFunction.java` | `ddd6b8b2bb5241ec20103b717c17fbd601cb463b377c4ec210566862d58fbe79` | 14–22,45–54: float storage and scalar return. |
| `world/level/levelgen/densityfunction/op/BinaryFunction.java` | `fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea` | 35–78,391–442: constant-add specialization and float addition order. |
| `world/level/levelgen/densityfunction/DensitySampler.java` | `e9070c070d4712ca6ae72770524e0ba08c4fc991049490a57409bd705359307d` | 26,34–35: float sampler contract; no double seam. |

Java max/min zero ties in the finite construction preserve their selected signed
zero behavior. Constants and equations above are bounded compatibility facts;
the Rust ownership, flat representation and error/resource policies are original.

## Affected checks and evidence limits

At raw source freeze, authoring format, compilers, lint and tests are **NOT RUN**.
ROOT subsequently owns the exact compiler/cache allocation. The approved plan
uses the existing target and bounded supervisor, offline/locked/j1 commands,
full source/environment/Git and process-identity bookends, and the existing
identity/content-bound exclusive lease. No extra Rust slot, cache, target or
tool installation is added.

The minimal affected checks are scoped formatting for seven touched Rust files,
strict world/integration Clippy, new `terrain_offset` world cases in debug and
optimized profiles, and one new `terrain_offset_` integration case in both
profiles. Four existing `overworld_router` cases are included because its
eight-node table is extracted. Other accepted noise, foundation, comparator,
DB7 and POSIX suites are reused rather than rerun.

The four new world cases cover controlled knots, ordered Hermite bits and
nonzero-slope extrapolation; the float-width seam; lazy coordinate/cache/work
and error behavior; seeded composition through existing geographic inputs,
gradient clamps and cache credits; and new graph topology/late inactive-error
guards. The two ocean-root interior bit vectors were authored with separately
rounded binary32 operations in a small original calculation, not captured from
Java or from this Rust implementation. Seeded delegate comparisons verify
wiring and selected scope only.

No genuine Java spline/offset/depth numeric dataset exists. The retained390
domain also does not include these newly implemented fields. No independent
Java oracle, native-volume equivalence, terrain block-state/biome/heightmap/
metadata comparison, remaining dimensions, or universal parity is claimed.
Historical blending, amplified/large-biome modes, factor/jaggedness, remaining
router/final density, aquifers/caves/surfaces/ores/features/structures, native
default activation and release integration remain unfinished. The genuine V19
origin diagnostic and all its coverage/mismatch counts are unchanged.

Today’s source/check window ends20:00UTC (16:00NewYork), with long-check admission
cutoff19:35UTC and owned-process cleanup/checkpoint by19:55UTC. Full approved
operation and cleanup bounds must fit. No reference, Java, VM, cloud, CI,
deployment, saved-world or security operation is authorized by this component.
