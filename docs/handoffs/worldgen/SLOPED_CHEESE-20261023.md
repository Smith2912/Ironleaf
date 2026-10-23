# Normal unblended sloped cheese

This original Rust component joins accepted offset/depth, Factor/Jaggedness and
Base3D in the normal unblended sloped-cheese scalar graph, before caves. It stages
explicit positive-density fill/default snapshots through the existing
`generate_density_session_chunk` and `WorldSession` entry. It is not final
density, a full vanilla terrain generator or default server activation.

Base: accepted `9f151e5de607f4760460db293df1404cee7b266d`.
Branch: `codex/overworld-sloped-cheese-20261023`.
ROOT admitted these seven paths in
`CURRENT_CHECKPOINT-SLOPED-CHEESE-SCOPE-20261023.json`; publication and saves remain
with ROOT. No other owner's source, tests, references or runtime are changed.

## Exact composition

The 22-node program shares the eight existing router inputs and point-local
memo. Nodes 8-10 are accepted offset, Y gradient and depth; 11 is Factor; 12-15
are the accepted unscaled Jaggedness, JAGGED noise, half-negative and product.
The remaining steps are deliberately ordered:

1. Add depth on the left to actual Jaggedness on the right.
2. General Multiply samples that sum first, returning positive zero and skipping
   Factor if the sum is either zero sign. Otherwise multiply by Factor.
3. Quarter-negative leaves positive input unchanged; all other finite inputs
   multiply by binary32 .25, retaining its own rounding and negative zero.
4. Constant Multiply always evaluates its child and multiplies by binary32 4.
   It has no general Multiply zero shortcut. Do not fuse steps 3 and 4: a
   negative minimum subnormal rounds to negative zero in step 3.
5. Add initial density on the left to accepted scalar Base3D on the right.

All intermediate density values must be finite. Constant multipliers must be
finite at admission; children must precede parents. The old 64-node bound and
existing offset/shape spline bounds, coordinates, noise definitions and sampler
math are unchanged. There is no registry, arbitrary callback sampler or new
generation interface.

## Seeds, ownership and resources

`NormalOverworldSlopedCheese` has one seven-definition normal noise state and
one separately owned accepted `NormalOverworldBase3d`. Construction completes
the fallible program, definition allocation and state first. The accepted Base3D
constructor runs last and atomically charges its separate caller credits:
two root words, one terrain-name hash and actual forty-constructor draw costs.
No fallible allocation follows that commit. Named noise binding subsequently
uses the existing per-key `WorkCredits` transactions without refunds.

`bind_with_base3d` accepts an immutable typed Base3D owner and checks its seed
against `WorldRandomState` before any noise binding charge. The only change in
`blended_noise.rs` is a crate-private seed getter; no construction, RNG, scalar
or volume arithmetic is changed. Existing state admission already rejects
non-Overworld and legacy modes. Old `bind` keeps its behavior for old nodes;
any program declaring the new Base3D node needs its owner even if that node is
not selected during sampling. Missing owners refuse before binding charges.

Base3D sampling calls the accepted scalar kernel with its fixed forty-layer
bound. Node visits and layer samples are distinct units: one Base3D node is at
most forty layers, the generic 64-node graph is at most 64*40 Base3D layers per
point, and this fixed graph contains one Base3D node, at most forty layers per
point. A repeated reference uses the existing point memo. No per-point heap
allocation, new cache, relaxed coordinate bound or construction during sampling
is introduced. This makes no native-volume or interpolation equivalence claim.

## Finite retained reference facts

The retained private server index and manifest were checked first. Selected
ordinary files under the existing Minecraft26.3 source root were hash-bookended
and read in bounded spans. No game source, JAR, assets or registry data enters
the original product/build/runtime, and no Java execution occurred.

| File | SHA-256 | Selected facts |
| --- | --- | --- |
| NoiseRouterData.java | 4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470 | 129-147: initial plus Base3D sloped cheese precedes caves/final density; 369-372: depth sum is product's left operand, quarter-negative then constant 4 |
| densityfunction/op/UnaryFunction.java | 05b148a56b783c81cf5e414a623013c2efbda6cfa1a020525ca3d57302544845 | 37-38,217-235: selected quarter-negative factor .25 and f32 positive branch |
| densityfunction/op/BinaryFunction.java | fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea | 119-158,501-517: constant specialization always multiplies its sampled child; 550-553: general product's left-zero shortcut |

Existing seed and forty-Perlin scalar/volume qualification is reused from
`d71609534cd3b6e765427785c0560f4a2e778812`; spline inputs and tree facts are reused
from accepted bb995 and 9f151. No foreign implementation body is copied.

## Verification and remaining gates

Admitted checks are six touched Rust files' formatting, strict world/integration
Clippy, five new world cases in debug and optimized profiles and one new
`sloped_cheese_` session case in both profiles. The new cases directly exercise
old-bind compatibility, missing/mismatched seed refusal before charges,
ordered zero/subnormal/overflow arithmetic, kernel delegation, partial binding
transactions, graph memo/bounds and adjacent session staging with seed and late
work failures preserving prior custody. Unchanged Base3D, full native volume,
offset/shape/router/foundation, DB7, comparator and 390 suites are not repeated.
Actual source-bound results and final commit/process/lease evidence belong in
`SLOPED_CHEESE_CHECKS-20261023`; this source document does not claim unrun checks.

These are authored/source-fact/delegate/session checks, not genuine Java numeric
or generated-chunk parity. Existing 390 rows exclude this field and its spline
dependencies. Genuine V19 coverage remains seed0 Overworld origin, 98,304 cells:
48,187 name mismatches, 50,117 semantically unqualified, zero certified equal,
with a different generator and phase. No new genuine comparison follows here.

Native volume composition, interpolation, caves, aquifers, biome selection,
surfaces, ores, features, structures, blending, other dimensions and final/default
playable generation remain unfinished. This sloped-cheese field is a real
pre-caves dependency, not an invented no-caves final terrain pipeline. The
foundation chain still requires future reviewed integration into the playable
branch; this seven-file delta alone does not perform that release integration.
