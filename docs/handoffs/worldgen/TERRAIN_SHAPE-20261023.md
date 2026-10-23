# Normal unblended Factor and Jaggedness

This original Rust component builds the normal unblended Factor and unscaled
Jaggedness fixed spline trees and composes actual Jaggedness with the selected
JAGGED noise and its half-negative transform. It uses the existing scalar
density evaluator and `generate_density_session_chunk` entry into `WorldSession`.
It does not activate a default server generator or complete vanilla terrain.

Base: `bb995c209964d4a52d422f4ccac95b8148abaeb6` (accepted offset/depth).
Branch: `codex/terrain-shape-20261023`; worktree: `terrain-shape-candidate`.
ROOT admitted exactly the nine files named in
`CURRENT_CHECKPOINT-TERRAIN-SHAPE-SCOPE-20261023.json`. Other owners' work is
preserved. Release, Railway and save custody stay with ROOT.

## Behavior and bounds

- The accepted private flat spline storage/evaluator is extracted into
  `terrain_spline_core.rs`. Offset retains its public three-coordinate API,
  41-curve/256-knot/depth-5/32-visit limits and selected arithmetic. Its internal
  admission excludes the fourth raw-ridges axis. There is no public arbitrary
  spline builder, registry, parameter loader or per-point heap allocation.
- Factor uses 25 curves and 86 knots, with local caps 25/96/depth-5/32-visits.
  Unscaled Jaggedness uses 12 curves and 33 knots, with local caps
  12/40/depth-5/32-visits. Root-to-value paths have at most five levels;
  binary selected interpolation therefore needs at most 31 visits. Zero-tangent
  extrapolation, strict-greater knot search, ordered child evaluation even at
  an exact interior knot, f32 Hermite operations and lazy axis memoization are
  shared with the accepted offset evaluator.
- Shape's controlled sample array is explicitly continents, erosion, raw
  ridges, folded ridges. Production callbacks remain lazy through the private
  four-axis core; the accepted public `TerrainCoordinate` enum is unchanged.
- Factor's four erosion regions distinguish raw-ridge controls from folded
  controls in both shattered and non-shattered branches. Jaggedness's folded
  high-slice middle is computed with ordered f32 operations, not replaced with
  a rounded decimal. Normal-mode constant transforms are identity.
- `NormalOverworldShape` owns seven definitions, independently of the accepted
  six-key router/terrain owners. Factor and unscaled programs declare nine
  nodes and bind six keys; actual Jaggedness declares twelve and binds seven.
  Existing 64-node topology/work/finite guards and per-key credit transactions
  remain. Successfully bound keys survive a later refusal without refunds.
- JAGGED selects octave -16, sixteen unit modifiers, normalized initial weight
  32768/65535 and nonzero span 15. The existing modern parity-correction helper,
  world seed/name derivation, normalization and sampler are reused. Coordinate
  scaling is x/z 1500.0 in f64 and y 0.0, within the existing noise bound for
  vanilla's +/-30 million domain. No coordinate guard is raised.
- Half-negative is f32 `input > 0 ? input : input * .5`, preserving negative
  zero and rounding subnormal inputs. The existing general Multiply evaluates
  the unscaled spline first; either zero sign returns positive zero and skips
  right sampling. This is separate from binding all declared noise keys.

## Retained reference exposure

The existing private index/manifest was checked first. Selected ordinary local
files under the retained `server-26.3/net/minecraft` tree were read in bounded
spans, with SHA-256 identity verification. These are finite construction and
operation facts, not executed Java outputs. No decompiled implementation,
JAR, assets or generated registry dataset enters product/build/runtime.

| Selected file | SHA-256 | Relevant finite facts |
| --- | --- | --- |
| data/worldgen/TerrainProvider.java | 8210e8d95db11b9b6dde7f976a6c5c9a7423ec2df6db9ccc07bd20c5e82073c4 | Lines 37-107: normal roots and every erosion/ridge/raw-ridge helper needed by both trees; f32 peaks-and-valleys and computed middle |
| world/level/levelgen/NoiseRouterData.java | 4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470 | Lines 97-104,129-140: raw vs folded axes, JAGGED scales, spline/half-negative multiplication; blending excluded |
| data/worldgen/NoiseData.java | 99a637f00dafe4918c9058daf541e511db5c1b9a4e3a662b7b4e6f868f2594d0 | Line 50 and registration helper: JAGGED -16 with sixteen unit modifiers, createParity |
| world/level/levelgen/Noises.java | 4823b437fab8438f3931d33de01d53a3c5086db870e07375132372b5f443af52 | Line 53: minecraft:jagged |
| world/level/levelgen/synth/NormalNoise.java | 882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c | Lines 63-82,92-116,123-181: weights, ordered target/deviation, modern createParity correction and span |
| world/level/levelgen/densityfunction/op/UnaryFunction.java | 05b148a56b783c81cf5e414a623013c2efbda6cfa1a020525ca3d57302544845 | Lines 34-35,217-235: f32 leaky-ReLU factor .5 and positive branch |
| world/level/levelgen/densityfunction/op/BinaryFunction.java | fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea | Lines 543-555: existing scalar Multiply's left-first zero shortcut |

## Verification and handoff

Only affected checks are admitted: eight touched Rust files' formatting,
strict world/integration Clippy, five new shape tests plus four accepted offset
tests in debug and optimized profiles, and the integration `terrain_` filter
(old offset case plus new shape case) in both profiles. Offset cases are relevant
because its evaluator is extracted; the unchanged router/foundation/comparator,
DB7, full workspace and reference checks are not repeated. Source-bound actual
results, exact final commit and process/lease cleanup evidence are handed off
externally under `TERRAIN_SHAPE_CHECKS-20261023`; this document does not claim
unexecuted checks passed. ROOT's existing sole-cache/bounded-runner limits apply.

The tests are authored knot/arithmetic/branch/guard cases, seeded delegation to
accepted math and actual session staging/failure-atomicity checks. They are not
genuine Java Factor/Jaggedness comparisons. Existing 390 numerical rows exclude
these fields. The genuine V19 origin diagnostic remains 48,187 name mismatches
and 50,117 semantically unqualified cells of 98,304, using a different generator
and phase. No certified equality or new genuine coverage follows from this work.

Blending, amplified terrain, the complete final-density router, interpolation,
aquifers, caves, surfaces, ores, features, structures, biome selection, remaining
dimensions and the multi-seed/adjacent/negative/structure comparison matrix are
unfinished. Future playable integration must compose the reviewed foundation
chain; the final nine-file delta alone is not that integration.
