# Fixed supplied-state normal-noise corner volumes

Base `bf3a21d4d3c72c05b9d396df63705c59f5761f32`, isolated branch
`codex/normal-corner-volume-20261023` in `normal-corner-volume-candidate`.
Exactly seven paths were admitted by
`NORMAL_CORNER_VOLUME_ROOT_SOURCE_ADMISSION-20261023.json`, following proposal
19545 bytes/SHA256 `01c8af5d0378ee70ed3d6f9c3841e027cf2f96aafca2df2bb66204865600f2c2`.
Other owners and their sources remain preserved.

This is an original **normal-noise leaf** sampler over existing supplied
immutable state. It does not select or certify a seed, field, dimension settings,
normalization recipe, density phase or genuine Java output. No Base3D, graph,
session/default generator, materials or implicit interpolation conversion is
added. Actual normal chunk generation and matching reference values remain open.

## APIs and fixed geometry

`SuppliedNormalNoise::sample_normal_corners(position,xz_scale,y_scale,limits)`
uses the source plain-noise volume amplitude 1. Both scales are explicit finite
f64 caller parameters. `sample_shift_b_input(position,limits)` uses source
scales .25/.25 and amplitude 4; it returns the raw transposed plane, without
broadcasting it into a density field.

`NormalNoiseLattice` privately owns its checked frame, values and measured work.
Getters are immutable. It is not constructible from arbitrary supplied values
under a native or phase certificate.

| Domain | Sizes | Origin | Steps | Last sample | Inclusive extent |
| --- | --- | --- | --- | --- | --- |
| Main | 5,49,5 | chunkX*16,-64,chunkZ*16 | 4,8,4 | X/Z+16,Y320 | X/Z+19,Y327 |
| ShiftB input | 5,5,1 | chunkZ*16,chunkX*16,0 | 4,4,1 | Z+16,X+16,0 | Z+19,X+19,0 |

Y-fast index is `y+(x+z*sizeX)*sizeY`. The transposed Y axis is world X, not
build-height Y. Origins and inclusive extents use checked i64/i32 arithmetic.
The Y320 input corner does not widen any existing block/output height limits.
ShiftA is not flattened: a future source-correct Y-scale-zero main leaf still
has all 49 Y indices and active Perlin Y offset.

## Arithmetic and unchanged owners

Existing construction and every scalar, planar and smeared method body remain
unchanged. The existing 32-octave/64-layer stack preserves interleaved first and
second noise states, supplied normalization/cast behavior, second frequency
factor 1.0181268882175227 and finite signed coefficients.

The new volume sampler stages f64 `externalScale*storedFrequency` and f32
`sourceAmplitude*storedWeight` once per layer. Block coordinates multiply these
combined scales afterward. It never calls the outer scalar stack with an
already-scaled point. Layer order is retained, including zero weights; inside
each layer traversal is Z/X/Y with integer-coordinate reconstruction.

A new crate-private unsmeared volume-point entry retains the existing 2^40
input bound, f64 wrapping/offset/floor/subtraction and separate f32 fraction
casts. It calls the unchanged volume dot helper: XZ terms, then Y; the unchanged
f32 fade and X/Y/Z lerps follow. It never uses a zero/epsilon smear scale or FMA.
Recomputing pure corner lookup values instead of retaining source floorY cache
values preserves the same point arithmetic; its work counts are its own bounds.

Every output starts at +0f32. Each layer samples, multiplies by its precomputed
weight and adds to the existing output, checking finite sample/contribution/sum.
There is no post-sum ShiftB scaling, clipping, missing-state substitution or
zero-weight bypass. Supplied finite coefficients can still overflow; explicit
Rust refusal is not a universal reference claim for malformed supplied state.

## Work, payload and failure custody

For N=1225 or25 and L<=64, checked preflight precedes allocation/sampling:
N output values; N*L layer samples/weighted additions; L parameter sets;
6*L endpoint admissions plus3*N*L point-coordinate admissions; 4*N output bytes.
All six caller maxima are checked. Endpoint checks use actual sampled extents,
not fictitious +19 samples; integer +19 geometry is checked separately.

| Maximum64 layers | Main | ShiftB input |
| --- | --- | --- |
| Output values / output payload bytes | 1225 /4900 | 25 /100 |
| Layer samples / weighted additions | 78400 | 1600 |
| Parameter sets | 64 | 64 |
| Coordinate admissions | 235584 | 5184 |

The single fallible output reserve is followed by fixed zero initialization;
there is no per-point/layer heap or caller-buffer mutation. Two fixed f64 arrays
and one f32 array of64 entries stage 1280 coefficient payload bytes on stack.
Output-payload limits exclude fixed stack, allocator overhead and borrowed
sampler storage; they are not total CPU, stack or RSS limits. Successful measured
work must equal preflight. Failure drops all staged output, preserves immutable
input and publishes nothing; no successful-work refund is promised.

## Evidence and proposed checks

Retained facts are reused from `NORMAL_BULK_INPUT_GAP_STUDY-20261023.json`,
21280 bytes/SHA256 `fa9eabc5266258857a6dc2d07e4de4fea021fc808e283c7e72d37eacfd34c80f`,
and its six pinned NormalNoise/NoiseStack/Perlin/Gradient/NoiseFunction/ShiftNoise
sources. Ordinary local access and hashes were rechecked without a broad audit.
No reference source body, JAR, asset or generated registry entered the product.

Four meaningful authored cases cover scale grouping/interleaving and shared
negative/positive chunk faces; ShiftB transposition and pre-accumulation scaling;
all limits/maximum zero-weight work and coordinate boundary; late finite-state
overflow and unchanged input custody. Seam checks are original metamorphic
continuity, not an independent numeric oracle.

Fixed numeric witnesses are explicitly **AUTHORED**, never Java or new Rust
outputs used as expected data. ROOT's identity/shifted-permutation witness gives
native zero versus scalar -2^-48 at world(24,0,0), scale .1/frequency10. Frequency0
identity states at offsetsX .5/1.5 give exact +.5/-.5: interleaved large cancelling
pair then small pair yields1. Min-subnormal weight yields ShiftB bits4 when4 is
applied before each .5 contribution, versus zero for post-sum scaling. Two MAX
octaves with+.5 samples overflow only at the third addition, layer2/index0.
The authored boundary scale bits41e924eb2f8dbfe3 reach exactly2^40 at Y320 in
the second layer; the next scale ULP exceeds it.

The asymmetric25-value ShiftB array was frozen by a separate strict-f32 Python
source-arithmetic calculation, not this Rust implementation:
`NORMAL_CORNER_AUTHORED_WITNESSES-20261023.json`,2037 bytes,
SHA256 `385a344f6602e043f7e3399da4e0bc5cc1109d6376e5f7e55219b84494247a6f`.
Those controlled fixtures support regression checks, not vanilla equality.

After freeze: fmt6 Rust files, strict world/all-targets, new target4 cases debug
and optimized (8 executions), then one existing independent review. Actual
results/pins/resource closure belong in the separately admitted check packet.
No unchanged component/full-workspace rerun is implied.

There is no accepted matching Java leaf-volume raw-f32 oracle. Official390 is
absent/wrong domain; V19 final blocks cannot be inverted into these leaf values.
The genuine older seed0 origin diagnostic remains48187 name mismatches,
50117 unqualified cells,0 certified equal, different generator/phase. Normal
bulk graph, blend/.64, interpolation integration, final density/materials,
biomes/features/structures/dimensions and genuine comparison matrix are unfinished.
