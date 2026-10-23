# Selected normal underground inputs

Original Rust cavern density, raw pillars and cutoff pillars, sharing one fixed
50-node table and twelve canonical definitions. The three roots are 34, 47 and
49. This supplies the remaining scalar inputs to underground assembly; it does
not assemble that branch or activate a terrain generator.

Base: accepted `b3913b3b4d6c0e91e8f167a719f17fca993bf329`. Worktree/branch:
`overworld-underground-inputs-candidate`,
`codex/overworld-underground-inputs-20261023`. ROOT admitted exactly five paths in
`CURRENT_CHECKPOINT-UNDERGROUND-INPUTS-ADMISSION-20261023.json`. ROOT retains
publication, default integration and saves; all other owners' work is preserved.

## Arithmetic and operation order

Nodes 0..21 call the same accepted private sloped-cheese table factory. Layer
noise uses X/Z scale 1 and Y scale 8; square its f32 result then multiply by 4.
The source single-frequency overload changes Y only, also for cheese: X/Z 1,
Y `0.6666666666666666D`. Add 0.27f to cheese and clamp [-1,1]. Separately multiply
sloped cheese by -0.64f, add 1.5f, then clamp [0,0.5]. Add cheese on the left and
the sloped term on the right; finally add layer on the left and that sum on the
right. The two additions and all earlier roundings remain separate.

Pillar noise uses X/Z 25 and Y 0.3, then constant-times-two. Rareness samples at
1/1 and maps [-1,1] to [0,-2], with ordered f32 gain -1 and bias -1. Add the
scaled pillar on the left and rareness on the right. Thickness samples at 1/1,
mapping to [0,1.1] with gain and bias both f32 0.55 (bits 0x3f0ccccd). Cube that
mapped thickness with the accepted `(x*x)*x`. The final general product keeps
the pillar/rareness sum on the left, so either left zero returns +0 without
sampling the Cube branch. Cutoff uses the existing RangeChoice with inclusive
-1000000f and exclusive 0.03f; inside returns -1000000f, outside returns the
same raw-pillar node, reusing its point-local memo and work charge.

The layer square reuses `Multiply(input,input)`: either zero sign produces +0,
and other finite inputs evaluate the shared child once and multiply x*x. This
has the selected square's numerical result, including subnormal underflow;
overflow still refuses at the square node before a later constant multiply.
No operator, noise kernel, interval framework or existing API is changed.

## Construction, binding and limits

The existing six router plans and jagged plan are unchanged. Five new canonical
createParity rows reuse `selected_parity_noise`:

| Key suffix | Base octave | Modifiers | Initial adjustment | Nonzero span |
| --- | --- | --- | --- | --- |
| cave_layer | -8 | [1] | 1 | 0 |
| cave_cheese | -8 | [.5,1,2,1,2,1,0,2,0] | 256/511 | 7 |
| pillar | -7 | [1,1] | 2/3 | 1 |
| pillar_rareness | -8 | [1] | 1 | 0 |
| pillar_thickness | -8 | [1] | 1 | 0 |

All keys use the `minecraft:` namespace. Definition preparation, all three
programs and the ordinary normal-Overworld/nonlegacy shared state finish before
the accepted immutable Base3D constructor commits caller credits. No fallible
work follows Base3D. Every binding eagerly prepares all twelve declared keys,
including pillar-only fields, in the existing declaration order. Each binding
also requires the seed-matched Base3D owner because all three programs contain
the sloped prefix. Missing/wrong-seed owners refuse before any key charge.
Successful key constructions remain charged and cached on a later failure;
construction and Base3D credits are separate. Samples consume no caller noise
construction credits and allocate no per-point heap.

The existing 64-node per-program, 32-definition, coordinate and finite/work limits
remain. A sample reports its selected node visits, separately from Base3D's
40-layer sampling bound. The existing density chunk/WorldSession entry accepts
each bound field. No stored world, resident baseline or default generator changes.

## Retained reference and provenance

The standing private reference index and manifest were checked before study.
Relevant existing 26.3 files were hash-bookended for bounded read-only facts:

| Retained file | SHA-256 | Facts |
| --- | --- | --- |
| NoiseRouterData.java | 4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470 | 206-216 pillar equation; 231-243 cavern/underground order |
| NoiseData.java | 99a637f00dafe4918c9058daf541e511db5c1b9a4e3a662b7b4e6f868f2594d0 | 26-41 parameter rows |
| Noises.java | 4823b437fab8438f3931d33de01d53a3c5086db870e07375132372b5f443af52 | pillar/layer/cheese key suffixes |
| densityfunction/DensityFunctions.java | 8800f71812ca6039e33abba9bc88834a2e93a0d117b13ae72f65e2eca6ba4752 | 234-244 noise overloads; accepted mapping operation order reused |
| synth/NormalNoise.java | 882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c | createParity row construction; accepted finite normalization recipe reused |

Cube, RangeChoice, general product, canonical seed/cache and selected noise
sampling contracts are accepted prior work. Code and controlled fixtures are
original; no source/JAR/assets/registry datasets enter product/build/runtime.
No Java execution, alternate decompilation/download, upload or third-party
implementation import occurs. These facts do not establish a clean-room claim
or observed Java result vectors.

## Validation and next dependency

Admitted six checks: fmt4, strict world/integration Clippy, five new world cases
(one private table/Base preflight and four external) plus one actual-session
case, debug and optimized. Exact `underground_inputs_` filter with lib plus new
target leaves the seven older lib and twelve older session cases filtered.
Coverage includes canonical modifiers/zeros/normalization, three-seed delegated
equations, Y-only frequency and boundaries/negative coordinates, square/Cube
float seams, cutoff threshold neighbors/lazy memo/work, twelve-key partial
binding/no refund, Base-last credits, topology/finite errors and three fields
staging adjacent chunks with seed/late-failure preservation and no persistence.
Actual frozen-source results belong to `UNDERGROUND_INPUTS_CHECKS-20261023`.
No old baseline/DB7/390/comparator/native-volume checks are repeated.

Full underground assembly remains a separate reviewed dependency. The old
entrance/sloped union needs 48 nodes, plus 17 for spaghetti 2D: already 65 before
the remaining operations. Adding these cavern/pillar inputs and final branch
arithmetic requires fixed named component composition with explicit aggregate
work accounting, one shared canonical seed/cache and lazy same-point reuse.
Separate public sample calls reset memo/budget, and eager precomputation changes
guard/branch work; neither is an acceptable hidden substitution. The 64-node
per-program bound must remain, with no claim that total work is globally 64.
That sampler/API design, and any corresponding file ownership, need separate
review; this milestone adds no arbitrary graph nesting, registry or fallback.

No genuine Java oracle exists for these fields. Accepted V19 remains seed0,
Overworld origin, 98,304 cells: 48,187 canonical-name mismatches, 50,117
semantically unqualified, zero certified equal, with different generator/phase.
No new capture or candidate export occurs. Full underground, noodles, slides,
interpolation, aquifers, biome selection, surfaces, features, structures, other
dimensions and default/playable parity remain unfinished.
