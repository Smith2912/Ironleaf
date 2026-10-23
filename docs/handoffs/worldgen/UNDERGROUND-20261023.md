# Fixed normal underground scalar assembly

Original Rust full selected `underground` scalar branch, using accepted cavern,
entrance, 2D spaghetti, roughness and cutoff-pillar fields:

`max(min(min(CavernDensity, Entrances), Spaghetti2D + Roughness), CutoffPillars)`

Base: accepted `66c33c150f122cdbe003902288a8eb190a67f7c1`. Isolated worktree/branch:
`overworld-underground-candidate`, `codex/overworld-underground-20261023`.
ROOT admitted exactly nine paths in
`CURRENT_CHECKPOINT-FIXED-UNDERGROUND-ADMISSION-20261023.json`. ROOT retains
publication, live saves and default integration. All other owners are preserved.

This assembles the actual scalar branch and returns the existing bound density
type for the actual density chunk/WorldSession path. It precedes the overall
surface/underground choice, slides, noodles, interpolation and voxel material
selection. It does not activate or qualify the default playable generator.

## Lazy evaluation and range contracts

Evaluation charges final Max, outer Min and inner Min before entering cavern
density. If cavern <= entrance lower bound, retain cavern unchanged; otherwise
sample entrances and apply finite Java Math.min ties. If that result <= the
2D-plus-roughness lower bound, skip the sum. Otherwise charge Add, sample 2D
first, then roughness, add with f32 rounding and apply Min. If the resulting
left value >= cutoff-pillar upper bound, retain it; otherwise sample cutoff
pillars and apply Java Math.max ties. Equality shortcuts preserve the left zero
sign. No leaf is eagerly evaluated for a numeric result.

The private preparation reuses the same actual canonical noise plans consumed
by the single state's definitions. Cave preparation retains its already-derived
entrance/roughness intervals and accepted ocean sloped interval witness. For
this composition only, the witness proves sloped*(-.64)+1.5 spans both [0,.5]
clamp limits. Layer radius gives [0,r*r]*4. Cheese radius is shifted by .27 and
clamped, then added to the proven sloped clamp interval in source order.

The 2D preparation retains its computed cave and Cube intervals, deriving the
clamped Max endpoints only when composition is requested. Inputs preparation
derives five radii only for composition. Pillar bounds use the old mapping,
product-bound and finite Java-tie helpers, ordered Cube endpoints and the
source cutoff interval. All participating ranges must be finite and ordered;
the binary pairs must overlap at zero, proving the selected guarded samplers
are used rather than a whole-expression compiler prune. No guessed [-1,1]
noise envelope, sampled bound, generic interval engine or public range API.

Old constructors retain their prior operation, allocation, key and credit
failure order. Their existing node tables and mathematical sampler bodies are
unchanged. Additional algebra/validation is gated to the new composition;
already-computed cave facts are copied without new old-owner refusal paths.

## Fixed binding, memo and work boundaries

Only the private binder may activate `DensityNode::NormalOverworldUnderground`,
and it accepts exactly one leaf at root0. Ordinary public bind methods reject a
context leaf anywhere before any declared key charge. A cached private flag
computed during existing program validation makes that check constant-time.
Component programs containing a context leaf are rejected before Base3D caller
credits; there is no recursively nested or caller-configurable graph path.
Existing public bind/sample signatures, 64 nodes per program and 32 definitions
remain unchanged.

There are five fixed roots and three stack memo buffers, each of 64 slots:

| Fixed root | Table/root | Same-point memo |
| --- | --- | --- |
| CavernDensity | accepted Inputs50 / 34 | Inputs |
| Entrances | accepted Cave50 / 47 | Cave |
| Spaghetti2D | accepted 17 / 16 | 2D |
| Roughness | same Cave50 / 30 | Cave |
| CutoffPillars | same Inputs50 / 49 | Inputs |

Entrances47 and Roughness30 reach only indices22..47, never the old sloped
prefix. Sloped0..21 is reached through Inputs/Cavern only; Base3D is sampled at
most once per point, within its separate accepted <=40-layer bound. Roughness
and raw pillars reuse their respective same-point memo values. The private
component evaluator calls the existing evaluator with that memo and the exact
same remaining budget; no public sample budget or memo resets inside it.

`MAX_UNDERGROUND_NODE_VISITS=98` bounds evaluator nodes only: Inputs50 + Cave26
+ 2D17 + assembly4 + outer dispatch1. Shortcuts reduce actual visits. This is
neither a global 64-node CPU claim nor a per-program limit increase. The actual
aggregate is returned through `DensitySample.node_visits` and charged by the
existing chunk/session budget. Base3D layers and normal-noise internals remain
their separately bounded work units.

Per point there are at most five zero-credit cache-hit child binds. Their noise
binding loops inspect at most 217 declarations (50+50+17+50+50), performing at
most 60 cache lookups (13+15+4+15+13). Both counts are tracked and checked
separately from node visits. Cached context/noise counts avoid an extra preflight
declaration scan; seed checks and shape checks are constant-time. No per-point
allocation or noise construction. Binding cache lookups and mathematical noise
work are not represented as evaluator-node CPU costs.

All preparations and programs precede one canonical 23-definition normal state,
then Base3D is built last with no following fallible work. The definition union
uses Cave14 (including the actual seven common router/jagged plans used for its
range witness), Inputs' five additional consumed plans and all four 2D plans.
The omitted Inputs prefix calls the exact same accepted seven factories. This
is a fixed union, not arbitrary definition deduplication or replacement.

Eager binding uses Inputs, Cave, 2D, Roughness and Pillars in fixed declaration
order: twelve unique keys, seven additional cave keys, four 2D keys, then cache
hits. Seed mismatch refuses before any key credit. Successful keys remain cached
and charged on later failure; no refund or shadow state. Sampling's child binds
use zero construction credits against this already-complete cache.

## Reference and provenance

The private reference index/manifest precedes bounded study. Reused retained
26.3 facts and identities:

| File | SHA-256 | Facts |
| --- | --- | --- |
| NoiseRouterData.java | 4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470 | 231-243 exact underground expression and order |
| densityfunction/op/BinaryFunction.java | fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea | selected Min/Max, strict whole-range prune tests, left guards and Java ties |
| densityfunction/DensityFunctions.java | 8800f71812ca6039e33abba9bc88834a2e93a0d117b13ae72f65e2eca6ba4752 | noise overloads and ordered mapping |
| synth/NormalNoise.java | 882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c | accepted canonical noise/possible-range recipe |

Parameter rows, keys, interval primitives, Cube and seed behavior use the accepted
component handoffs and retained pins. Code and controlled fixtures are original.
No decompiled source, JAR, assets, registry datasets or foreign implementation
enters product/build/runtime. No Java, capture, download/decompilation, transfer
or clean-room claim is made.

## Checks and missing evidence

Six admitted gates: scoped fmt8, strict world/integration Clippy, affected world
tests and new session test in debug and optimized profiles. The affected world
targets are the eleven density/binding regressions, four each for cave, 2D and
Inputs extraction, their three private cases, plus one new private and four new
external cases: 31 per profile. Five unrelated lib normalization cases are
filtered with explicit skips. Old DB7, complete baseline, 390, comparator and
native-volume checks are not repeated. Actual exact source, names/counts, logs,
process/lease closure and results belong in `UNDERGROUND_CHECKS-20261023`.

New coverage includes finite canonical ranges/overlap, dependency reachability,
all guards and zero ties, same-point roughness reuse, actual binding overhead,
aggregate exhaustion, recursive/ordinary-context rejection before credits,
23-key partial cache custody and seed preflight. Three seeds/negative coordinates
and height boundaries compare the full equation with accepted field delegates.
Negative chunk block signs also compare against those delegates. The actual
session test stages adjacent chunks with exact aggregate budgets and verifies
seed/late-failure custody without persistence.

There is no genuine Java oracle or new vanilla chunk comparison for this field.
Accepted V19 remains seed0 origin, 98,304 cells: 48,187 name mismatches, 50,117
semantically unqualified and zero certified equal, with different generator and
phase. No new export/capture occurs. Slides, noodles, interpolation, aquifers,
biomes, surfaces, features, structures, other dimensions, final/default terrain
and the parity matrix remain unfinished.
