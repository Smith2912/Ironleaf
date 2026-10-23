# Fixed normal 4x8 block-volume interpolation

Original Rust production numeric kernel over an explicitly supplied corner
lattice. Base: accepted `3744f33399c43574c1794e7c21df133bd5ef4063`.
Worktree/branch: `overworld-interpolation-candidate`,
`codex/normal-block-interpolation-20261023`. ROOT admitted exactly four files in
`CURRENT_CHECKPOINT-NORMAL-INTERPOLATION-ADMISSION-20261023.json`; ROOT retains
publication/saves and other owners' work remains preserved.

**The native bulk input producer is unverified and the generation pipeline is
unconnected.** No scalar corner callback, provider trait, default generator or
WorldSession adapter is added. A supplied finite array is not proof of Java,
seed, dimension settings, field identity or phase. For final normal terrain the
interpolator's input belongs after blendDensity/multiplication by 0.64 and its
output before squeeze/noodle minimum/beardifier. This kernel applies none of
those other stages, materials, biomes or features.

## Owned geometry and arithmetic

`SuppliedNormal4x8Corners` owns exactly 1225 finite f32 values: 5x49x5, Y-fast
index `y+(x+z*5)*49`. Its origin is chunk position times16, Y=-64; steps are
4/8/4. Last sampled corner is X/Z+16, Y320. The inclusive DensityVolume extent
is instead min+size*step-1: X/Z+19, Y327. Constructor checks both origin and
inclusive integer-coordinate extent, exact value count, finite values and input
payload capacity before one fallible allocation. It certifies only these
properties; no native provenance is attached.

`interpolate` supports full16 X/Z only, with full or nonempty clipped Y within
[-64,320). No configurable cell sizes, arbitrary strides or volume framework.
Global cell addressing uses floor division, including negative chunks/Y. Output
is Y-fast `yOffset+(x+z*16)*height`, exposed as an immutable owned volume.

Cell order is Z, X, Y. Within each cell, each block-Z offset computes four Z
lerps once, each X offset computes two X lerps. Every horizontal lerp is ordered
f32 `first + alpha*(second-first)`, including alpha0: there are no ConstFirst
endpoint shortcuts or fma. Y step is `(upper-lower)*0.125f32`; initial value is
`lower+step*f32(clippedY0)`. Write, then repeatedly add step for subsequent Y.
Do not replace this with independent lerp3 evaluations or replay earlier Y
additions to initialize a clipped cell.

Each published result must be finite. Finite input can produce a nonfinite
interpolation result, so that fails without returning a partially filled output.
The last addition after the final Y write still occurs, but its unused overflow
does not invalidate finite published values. A clipped result from the same
provided corners can differ from the corresponding slice of a full result;
no claim is made about a native producer's shape-dependent corner equality.

## Bounded work and failure custody

The five caller maxima are output samples, horizontal lerps, Y segments, Y
additions and live owned f32 payload bytes. Checked geometry/count/resource
preflight precedes the single output allocation. There is no per-point heap,
caller-buffer mutation, stored state or implicit refund promise after work.
Input remains immutable on every failure; a failed call publishes no output.
Actual successful loop counts are returned and checked against preflight.

| Full normal profile | Count |
| --- | --- |
| Input corners / payload bytes | 1225 / 4900 |
| Output values / payload bytes | 98304 / 393216 |
| Live owned payload bytes | 398116 |
| Cells | 768 |
| Horizontal three-operation lerps | 36864 |
| Y segments | 12288 |
| Published samples / Y additions | 98304 / 98304 |

Payload limits exclude allocator overhead, caller input storage and fixed stack
locals. Y additions include the unused last addition per segment. These are
explicit work units, not CPU costs or changes to density/node/cache limits.

## Reused source facts and tests

The standing retained reference index/manifest was checked first. Reuse ROOT's
bounded seven-file study without duplicate reference scans:
`ROOT_INTERPOLATION_REFERENCE_FACTS-20261023.json`, 7359 bytes,
SHA-256 `8689833d537df6f11ac84f47b9cffe38d6074f7a2070885afbb8cf6e6518ef30`.
It pins InterpolatedFunction.java (12490 bytes,
`3b27323a9dfd0fa0893f414b4821ffa922d29f4a8726e7598f0aed57c7076593`),
DensityVolume, Mth, NoiseChunk/Settings/Generator and NoiseRouterData. Selected
facts distinguish native Z/X/incremental-Y filling from scalar X/Y/Z lerp3.

ROOT's authored rounding witness (2314 bytes,
`d73e6583297ffbb29602385490e4babd804d251156416f2a6ffeb5b22d97d26b`)
is controlled strict-f32 math, not Java execution or a genuine fixture. The
13-ULP example produces full-cell offsets 0,2,4,6,8,10,12,14; clipping at Y0=7
produces 11 instead. An additional authored asymmetric eight-corner example
checks Z/X ordering, and the supplied MAX-14ULP/MAX example checks an unused
post-eighth-write overflow. No foreign implementation/source body, JAR, assets
or registry datasets enter product/build/runtime; no reference execution occurs.

Four admitted checks: fmt3 Rust files, strict world/all-targets, four new public
cases debug and optimized (eight profile executions). Actual source-derived
names, results, bookends and resource closure belong in
`NORMAL_INTERPOLATION_CHECKS-20261023`. Cases cover full counts/rounding and
asymmetric spots; negative geometry/Y-fast/clipped-Y differences; exact geometry,
NaN/overflow and all payload/work refusals with unchanged input; full constant,
affine, signed-zero and unused-final-add behavior. Old modules/kernels remain
source-identical and their closed tests are not repeated.

No genuine comparison or native-input qualification is added. Existing V19 is
still seed0 origin, 98,304 cells: 48,187 name mismatches, 50,117 semantically
unqualified, zero certified equal, different generator and phase. Native bulk
noise/density input and blend context, actual pipeline integration, remaining
postprocessing/noodles/beardifier, aquifers, biomes, surfaces/ores/features/
structures/dimensions and default/final vanilla parity remain unfinished.
