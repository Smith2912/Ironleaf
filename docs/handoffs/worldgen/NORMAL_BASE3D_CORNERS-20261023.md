# Native Base3D main corners

Original Ironleaf Rust, based on retained finite behavior facts and accepted
Ironleaf components. This input component is unconnected to the full normal
density graph, interpolation assembly, materials and default chunk generation.
No genuine Java corner-float comparison has run. No Java bodies, JARs, assets,
registry datasets or third-party server implementation are included.

Source-only ROOT admission: `NORMAL_BASE3D_CORNERS_ROOT_SOURCE_ADMISSION-20261023.json`.
Base `d483accfa0d3c19128d26cc6fe76fa86bf7042eb`, tree
`c68dd5e371fbd3be9da34b30ee1fe7faa235d86f`. Exclusive paths: append
`src/blended_noise.rs`, new `tests/base3d_corners.rs`, and this document. The
entire d483 blended-noise prefix is preserved. The older accepted d716 whole
blob differs by a later seed getter; whole-file identity with d716 is not claimed.
Existing scalar/block volumes, seed construction, session/export/default paths
and other owners' work remain untouched.

## API and geometry

`NormalOverworldBase3d::sample_normal_corners(position, limits)` borrows the
canonical forty-layer sampler without RNG, hashes, construction-credit changes,
cache installation or resident/snapshot publication. Its separate private-state
`Base3dCornerVolume` has immutable geometry/value/work accessors and checked local
coordinate getters; no arbitrary-value constructor or final-density conversion.

Reuse accepted `CornerFrame::main`: origin `[chunkX*16,-64,chunkZ*16]`, sizes
`[5,49,5]`, strides `[4,8,4]`, Y-fast index `y+(x+z*5)*49`. Last sample is
`[originX+16,320,originZ+16]`; inclusive extent is
`[originX+19,327,originZ+19]`. Checked i64-to-i32 origin/extent admission preserves
the accepted chunk interval `[-134217728,134217726]` on each axis. Y320 is a
corner input, not an extra generated block. Old `sample_volume` remains 16XZ
with block subranges of `[-64,320)`.

## Arithmetic and custody

Keep fixed XZ=`684.412_f64*.25`, Y=`684.412_f64*.125` and the existing stored
canonical frequencies, f32 weights and positive fudgeY. For each layer, combine
external scale with stored frequency in f64 before multiplying converted integer
world coordinates. Iterate each layer Z/X/Y. The existing native
`sample_smeared_volume` preserves XZ-then-Y dot grouping, raw-Y fade versus
fudged-Y gradient offset, epsilon and wrap. Scalar sampling is not an oracle for
this route.

Evaluate selector layers32..40 at XZ/80,Y/160, add each f32 weighted contribution
in layer order, then clamp each selector+.5. Evaluate low0..16 and high16..32
eagerly, even at selector0/1, before the existing endpoint-aware f32 `mix`.
No reassociation, f64 summation, scalar fallback or interpolation occurs.

Before allocation, checked output/layer/payload arithmetic and all three caller
caps admit exactly1225 outputs,49000 point-kernel calls and14700 bytes of live
logical f32 payload. Three fallible buffers are staged; returned payload4900.
Payload excludes allocator/Vec overhead, stack, borrowed sampler and test memory.
Work counts actual successful layer setups, finite weighted additions and final
outputs; an internal equality guard checks the completed counts. No per-point
allocation or global work occurs. Errors publish no partially filled result.
Finite samples/contributions/accumulators use the existing kernel/loop guards;
the final blend has a separate finite guard. Canonical construction does not
expose arbitrary bad amplitudes/layers. Allocation failure, arithmetic overflow,
missing-layer and defensive nonfinite branches are unexercised by public-state
tests; no injected invalid state is claimed as reachable coverage.

## Authored tests and hard work bounds

Four new tests only; existing baseline tests are not rerun. Independent
test-only equations reuse original authored Rust helper logic from the accepted
`tests/blended_noise.rs`, using readonly permutation/offset/layer parts and no
production sample method. This derivation is not a genuine Java fixture and does
not independently certify seed/RNG construction. Adjacency and old-kernel
overlap are separate metamorphic/delegation evidence.

| New test | New corner calls | Old one-block band calls | Independent equation evaluations | Point-evaluation bound |
| --- | ---: | ---: | ---: | ---: |
| source equations | at most6 | 0 | at most2280 | 296280 |
| frame/adjacent faces | 6 | 0 | 0 | 294000 |
| limits/custody | 5 | 0 | 0 | 245000 |
| old-volume overlap | 2 | 24 | 2000 | 345760 |
| all four, one profile | at most19 | 24 | at most4280 | 1181040 |

Each new corner call is49000 production point-kernel evaluations; each old band
is256*40=10240. Both debug and optimized first executions together are bounded
by2362080 point/equation evaluations, excluding compilation. Source-equation
survey constructs at most3 owners, baseline samples3 and confirmations3; other
tests construct1+1+2: at most13 owners/520 sequential Perlin constructors per
profile. Each owner receives explicit root2/hash1/terrain100000 credits, with
existing constructor refusal rather than unbounded draws. These upper bounds
are static test contracts, not measured completed-run claims.

The endpoint survey is exactly ordered seed `[0,-42,i64::MIN]`, Z`[-16,0,32]`,
X`[-64,-16,0,16,64]`, Y`[-64,0,64,312,320]`: at most225 tuples and1800 selector
equations. Stop when first choice0/interior/1 witnesses are found. Otherwise
fail/report missing categories without domain expansion or extra production
calls. At most3 confirmations add147000 native samples and120 eager independent
equations. Captured test output names actual source-derived seed/coordinate and
choice bits. Endpoint availability is unmeasured until approved execution.

Representative source-equation values cover three seeds and literal negative,
zero-height and Y320 points. Frame literals bind indices0,48,49,245,1224 to world
coordinates on nonconstant values. Both-axis getters refuse outside indices.
Shared negative-to-origin and positive faces include all49Y samples. Limit tests
admit exact caps, refuse every one-less/zero cap, sample both-axis positive and
negative integer limits, refuse the next chunks, and preserve readonly layers,
constructor draw count and caller-held credit remainder.

Old overlap compares two chunks at Y-64,0,312 against four one-block bands per
height. Local X/Z16 maps to an adjacent chunk at0; both16 maps diagonally. No old
full-height98304 fixture is allocated/repeated. All25 Y320 corners in each of
two chunks use independent equations; old `[320,321)` keeps its range refusal.

## Reused retained references

Private reference-first index/manifest and selected facts were already checked;
no new reference run/download/decompile or broad source study is needed.

| Retained file under `net/minecraft/` | SHA256 | Reused spans |
| --- | --- | --- |
| `world/level/levelgen/synth/BlendedNoise.java` | `800651ed2e30e800fc802181c11d431dfdf7e53e5c5a8175611b9a26db34c6eb` | 21-66,88-103 |
| `world/level/levelgen/synth/SmearedPerlinNoise.java` | `baf4dbabee127013c608e90f738af1b9815c3a268eb7cab0b807f39f952c2802` | 31-55,78-142 |
| `world/level/levelgen/synth/NoiseStack.java` | `b46103fc2b61439e65dbd8a91c322d4044da4c31005c55fda940b600a41162f0` | 41-50,73-81,138-164 |
| `world/level/levelgen/densityfunction/DensityVolume.java` | `b30e7b027e6bad97c8f4b166d483c8a69367dc650c70cb447c88d7722c78c5ba` | 1-89 |
| `world/level/levelgen/densityfunction/op/InterpolatedFunction.java` | `3b27323a9dfd0fa0893f414b4821ffa922d29f4a8726e7598f0aed57c7076593` | 49-220 |

Reuse accepted supporting RandomState/GradientNoise/PerlinNoise/LerpFunction/Mth
pins in `DENSITY_BASE_SESSION-20261022.md`. This is original implementation work,
with accurate reference exposure, not a legal clean-room guarantee.

## Checks and genuine comparison limits

At source authoring: formatter, compiler, runtime tests and independent source
review are NOT RUN. ROOT separately allocates finite author formatting and
source-bound affected checks; no baseline/d483/workspace rerun is requested.
Preserve any failure and stop at the first required failing gate. Current
controls require fresh headroom, exact-source custody, bounded native process
supervision and owned compiler lease/cache closure.

Existing genuine V19 seed0 normal Overworld origin diagnostic covers98304 cells
from the older random-column candidate:48187 canonical-name mismatches,
50117 semantically unqualified,0 certified equal. No current Base3D corner float
oracle, new normal chunk comparison, biome/heightmap/metadata matrix or universal
generation parity is certified. Final block NBT cannot recover float corners.
Capture remains with its existing owner under separate admission. This work
does not contact or alter SMP, saves, release, Railway or default branches.
