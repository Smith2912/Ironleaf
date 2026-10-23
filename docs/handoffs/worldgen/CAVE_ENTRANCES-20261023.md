# Selected normal cave entrances

This original Rust component adds normal cave-entrance density and the actual
`min(slopedCheese, entrances*5)` surface-with-entrances branch. It is not the
complete cave choice, underground branch or final terrain. Source 26.3 applies
the surface branch only for sloped cheese in [-1000000,1.5625); the other branch
remains unfinished. No substitute underground fallback, premature slide or
interpolation, native block identity or default generator is introduced.

Base: accepted `7a9f8dec01e2ec31482d9f26d12e7a62e535eaa1`.
Branch/worktree: `codex/overworld-cave-entrances-20261023`,
`overworld-cave-entrances-candidate`. ROOT admitted exactly seven files in
`CURRENT_CHECKPOINT-CAVE-ENTRANCES-SCOPE-20261023.json`. Release and saves remain
with ROOT; other owners' source and existing evidence are preserved.

## Selected graph and bounds

The accepted 22-node sloped-cheese table is extracted unchanged to a private
helper. The old public factory and owner retain their behavior. The new graph
appends 28 nodes, totaling 50 under the unchanged cap64. Its roots are entrance47
and surface49. The existing `WorldSession` density entry consumes these programs;
no production generation API changes.

The appended computation is roughness22-30, rarity/thickness/spaghetti31-40,
large entrances41-45, roughness-plus-spaghetti46, entrances47, constant*5 at48
and surface-with-entrances49. Precisely:

- Roughness is `map(roughness_modulator,0,-.1) * (abs(roughness)-.4)`, with the
  modulator as general Multiply's left operand and its existing zero shortcut.
- Rarity uses noise at xz2/y1. Strict `<-.5`, `<0`, `<.5`, else select
  .75,1,1.5,2. Each selected 3D noise samples f64 coordinates multiplied by
  `1.0_f64 / f64::from(rarity)`, multiplies the resulting f32 by rarity and then
  takes abs. Neither f32 coordinate division nor abs-before-weight is used.
- Spaghetti is clamp(max(first3D,second3D)+mappedThickness,-1,1), with thickness
  mapped to [-.065,-.088]. Large entrances are `(noise(.75,.5)+.37)` plus the
  existing Y gradient(-10,30,.3,0). Entrances take min of large entrances on the
  left and roughness-plus-spaghetti on the right; surface takes sloped cheese on
  the left and entrances*5 on the right.
- Map gain is `(toMax-toMin)/(1-(-1))`, then bias `toMin-(-1)*gain`, all ordered
  f32. The existing constant-multiply node always visits its input. Min/Max use
  the selected left-first sampler bound shortcut, retaining LEFT's exact zero
  when the shortcut applies. Otherwise Java's signed-zero ties are preserved.

`MinWithRightLowerBound` and `MaxWithRightUpperBound` are explicitly asserted
sampler instructions. Arbitrary caller-supplied bounds do not constitute proof
of mathematical min/max. The canonical typed owner derives its bounds privately
from the same canonical plans consumed into its state; no guessed [-1,1],
sample-based bounds or public proof registry is used.

For each noise, radius is the f32 cast of `(target_sum * 1/3) * 6`, using the
accepted corrected modern plan's compensated target. A private selected recipe
computes only the three needed right guards. It preserves ordered four-product
interval multiplication, positive zero for any zero bound factor, addition,
abs/union, clamp and min/max. The guards are the second 3D noise's upper bound,
roughness-plus-spaghetti's lower bound and entrances*5's lower bound. This is not
a generic density interval engine. Nonfinite, inverted or unsupported fixed
range intersections refuse construction.

Whole-expression pruning is also checked. Both nonnegative 3D ranges intersect
at zero; large and combined entrance ranges must each straddle zero. To prove
sloped cheese's source range intersects surface-right, canonical continental,
erosion and ridge radii must admit the selected ocean coordinate C=-.3, E=0,
rawR=0 and its folded value. The constructor evaluates the accepted original
offset, Factor and unscaled Jaggedness splines at that point, checking zero
Jaggedness and both signs after the normal depth Y endpoints and ordered gradient
operations. Selected Base3D's declared range contains zero: it sums positive
weights times symmetric smear ranges. This supplies a fixed overlap witness,
without implementing Base3D or spline range analysis. Witness/bound failures
return the existing invalid-derived-parameter error.

## Definitions, seeds and credits

Six new single-unit createParity rows are roughness/-5, roughness_modulator/-8,
3d_rarity/-11, 3d_thickness/-8, 3d_1/-7 and 3d_2/-7, with adjustment1/span0.
Cave entrance is octave-7, modifiers [.4,.5,1], adjustment4/7/span2. Existing
normalization, RNG, name hashing and noise sampling are reused. Together with
the old seven rows there are fourteen definitions under the unchanged cap32.

The new rarity node binds its key in existing declaration order. All declared
keys bind before sampling, even for the entrances-only root. Successful keys
remain cached and charged on a later refusal; there is no refund. The immutable
typed Base3D owner is seed-checked through the accepted binding path. All fallible
plans, bounds/witnesses, programs and state complete before the accepted Base3D
constructor commits its separate credits; no fallible work follows it. One
Base3D node remains bounded at forty layers per point. Density visits and layers
are separate units. No per-point heap, noise construction or coordinate-cap raise.

## Retained finite reference exposure

The private index/manifest was checked first. Selected ordinary retained files
were hash-bookended and bounded spans read; no Java execution, new download,
game source/JAR/assets or imported registry enters product/build/runtime.

| Selected file | SHA-256 | Facts |
| --- | --- | --- |
| NoiseRouterData.java | 4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470 | 141-147: actual placement before underground choice/final wrappers; 170-188: roughness/entrances; 401-412: rarity thresholds/scales/abs |
| NoiseData.java | 99a637f00dafe4918c9058daf541e511db5c1b9a4e3a662b7b4e6f868f2594d0 | 33-39,83-84: seven definitions and createParity |
| Noises.java | 4823b437fab8438f3931d33de01d53a3c5086db870e07375132372b5f443af52 | 36-42,80-82: selected minecraft keys |
| DensityFunctions.java | 8800f71812ca6039e33abba9bc88834a2e93a0d117b13ae72f65e2eca6ba4752 | 216-243,394-399: default scales and f32 mapping |
| op/IntervalSelectFunction.java | 3e4dabbbd3255be9b0278b4cf13d42fb0bbba50d917cf0fa55e8241c3940ed78 | 80-83,226-240: all-branch range union, strict scalar threshold selection |
| op/BinaryFunction.java | fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea | 200-310,range/scalar675/735: whole-expression pruning, interval operations and bound shortcuts; accepted constant/general product reused |
| generator/NoiseFunction.java | ea998a476624fa31a9eb253d4d9d49c0a25bb72eb8d4c10d5693fc08de6a000d | 55-56: normal-noise declared range |
| synth/NormalNoise.java | 882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c | 44-59: modern target-based symmetric range; prior parameter/constructor facts reused |
| util/Interval.java | f651f27e4f050fbe809040497b805ae8c307dd7a176a5a88a78ba4d5fe4759a9 | 45-69,90-153: finite selected bounds algebra, zero product rule |
| synth/BlendedNoise.java | 800651ed2e30e800fc802181c11d431dfdf7e53e5c5a8175611b9a26db34c6eb | 70-85,107-108: positive weighted sum of smear intervals |
| synth/SmearedPerlinNoise.java | baf4dbabee127013c608e90f738af1b9815c3a268eb7cab0b807f39f952c2802 | 21-22: symmetric smear range, used only for zero-membership proof |

## Qualification and genuine comparison limits

The six affected checks are touched Rust formatting, strict world/integration
Clippy, five new world cases (one private bound/witness case and four external
cases, exact `cave_entrances_` filter with --lib plus the new test target) in debug
and optimized profiles, and one new session case in both profiles. Old cases
remain filtered. Checks cover fixed plans/radii/guard bits, the range witness,
rarity threshold neighbors, reciprocal scaling, signed-zero shortcuts/ties,
inactive children, selected formula and accepted sloped-owner delegation,
topology/finite/work/cache/credit limits and adjacent session failure custody.
Actual exact-commit results and resource closure belong in
`CAVE_ENTRANCES_CHECKS-20261023`, not an unexecuted source claim here.

No genuine Java entrance/scalar oracle or new chunk comparison is claimed.
Existing 390 rows exclude the new fields. V19 remains the accepted seed0 origin
diagnostic: 48,187 name mismatches and 50,117 semantically unqualified cells of
98,304, using a different generator/phase. It can be reused without another
capture after a separately admitted source-bound full-height latest candidate
export and reviewed consumer/domain binding. The old consumer is sealed to the
86017 random-column candidate; do not weaken that seal or repeat its comparison.
A partial sign-stage comparison would still be diagnostic, not parity proof.

Underground caves, noodles, slide/final interpolation, aquifers, biomes, surfaces,
ores, vegetation, structures, remaining dimensions, native state/property and
phase equivalence, the multi-chunk matrix and actual default/playable integration
remain unfinished. No merge, deployment or save rewrite occurs in this component.
