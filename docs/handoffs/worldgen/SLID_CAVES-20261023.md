# Normal cave choice and raw slides

Original Rust scalar cave choice followed by the normal Overworld slides.
This field is **before postProcess, blendDensity, multiplication by 0.64, 4x8
interpolation, squeeze, the noodle minimum and beardifier**. None is approximated
or applied early. This is not FinalDensity, native-volume generation or default
playable terrain.

Base: accepted `b5e7d5ecd4753b2120220780dee6152332ebddd6`. Isolated worktree/branch:
`overworld-slid-caves-candidate`, `codex/overworld-slid-caves-20261023`.
ROOT admitted exactly seven paths in `CURRENT_CHECKPOINT-SLID-CAVES-ADMISSION-20261023.json`.
ROOT retains publication, saves and default integration. Other owners are
preserved. The typed bound field uses the existing density chunk/WorldSession
entry; no generation/session API change or world migration occurs.

## Exact scalar operations

Sample cached sloped cheese, then select SurfaceWithEntrances when its value is
in inclusive -1000000f / exclusive 1.5625f. Otherwise select the accepted full
underground scalar equation. Sample only the selected branch.

The normal top slide uses YGradient(240,256,1,0), first target -0.078125f and
caves as second input. The outer bottom slide uses YGradient(-64,-40,0,1), first
target 0.1171875f and the top slide as second input. The source overload selects
ConstFirstSampler, represented by the new finite/topological `ConstFirstLerp`:
evaluate alpha first; alpha == either zero returns captured first without
visiting second; alpha == 1 returns second exactly. Other finite alpha uses
ordered f32 `first + alpha * (second - first)`. No fma, algebraic replacement or
eager second evaluation. Generic alpha values are not silently clamped.

Returning second at alpha1 is necessary: subtraction can overflow or rounding
can change an otherwise finite endpoint. Returning first at alpha0 preserves
its zero sign and skips failing second inputs. The existing per-node finite,
memo and work checks apply to this operator. Existing operators are unchanged.

The fixed slide entry is five nodes: bottom gradient, top gradient, closed cave
leaf, top ConstFirstLerp and bottom ConstFirstLerp, root4. Ordinary public bind
rejects the cave leaf anywhere before any declared key charge, using a cached
constant-time context flag. The private cave binder accepts exactly this entire
canonical table/root. The old underground binder still accepts only its single
leaf/root0. Contexts are separate typed references, not a registry or arbitrary
nested graph interface. Plain component tables reject either context leaf.

## Shared ownership and work

One 23-key state and immutable Base3D remain. The same accepted preparations
build the old underground components; only the new cave mode adds Sloped21 from
Inputs50 and Surface49 from Cave50. The two tables share the same accepted pure
22-node factory. Preparation verifies their prefix identity before allowing
memo transfer. Both extra roots and all new validation finish before Base3D.
Old underground construction requests no extra roots or cave-only validation;
its allocation, failure, key/credit order and public behavior remain.

Three fixed point-local memos are reused. The selector samples Sloped21 into
Inputs. For the surface branch its identical 22-slot prefix is copied to Cave;
Surface49 reuses sloped/Base values. For underground the unchanged accepted
body receives those same three memos, point and remaining budget directly.
Its CavernDensity root reuses the selector's sloped prefix. Base3D is sampled
at most once while caves are active, and never when a slide alpha0 skips caves.
Roughness/raw-pillar reuse inside underground remains. No per-point heap or
noise construction, shadow seed/state or hidden budget reset.

Evaluator bounds are separate from all binding and noise internals:

| Selected work | Evaluator visits | Child binds | Declaration scans | Binding lookups |
| --- | --- | --- | --- | --- |
| Old underground unchanged | <=98 | <=5 | <=217 | <=60 |
| Active slid caves, underground branch | <=103 | <=6 | <=267 | <=73 |
| Active slid caves, surface branch | <=56 | 2 | 100 | 28 |
| Bottom clip | 2 | 0 | 0 | 0 |
| Top clip | 4 | 0 | 0 | 0 |

The 103 evaluator bound is slide entry5 + choice1 + selector22 + underground
body97 minus the already-memoed sloped22. No standalone underground dispatch
is charged inside the body. The surface bound is 5+1+22+28. These are logical
evaluator vertices, not CPU or global 64-node claims. Lerp/Y-gradient arithmetic,
normal kernels and Base3D <=40 layers remain separate internal work.

Initial eager binding has seven fixed roots, at most 317 declaration scans and
88 cache lookups, admitting exactly 23 unique keys. It precedes point sampling.
Per-point limits are separately checked with closed private constants; cached
context/noise counts avoid extra declaration preflight scans. Initial entry
shape checking examines its fixed five nodes and the entry's own binding loop
has five non-noise declarations. Those setup operations are not per-point child
binding scans. All seed preflights occur before charges. Partial successful keys
remain cached/charged without refund, independently of atomic Base3D credits.
The existing 64 nodes per program and 32 definitions remain unchanged.

## Reference facts and provenance

The retained private index/manifest was checked before bounded source study.
No reference execution, import, download/decompilation or transfer occurred.

| Retained file | SHA-256 | Selected facts |
| --- | --- | --- |
| NoiseRouterData.java | 4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470 | 143-147 caves/phase; 246-250 postProcess; 313-315 normal slide; 388-394 top/bottom order |
| densityfunction/op/LerpFunction.java | 257cfa7688702e65f659a4c2355503be8f2bd43856aea43179838f3bb7e2aaef | 23-51 constant-first compiler; 147-153 scalar endpoint laziness |
| util/Mth.java | 9fb5c751e4e199208b9e235f5a5c96886e757110cbdb1b644b6005d9a2e3a77c | 576-577 ordered float lerp |
| densityfunction/DensityFunctions.java | 8800f71812ca6039e33abba9bc88834a2e93a0d117b13ae72f65e2eca6ba4752 | 342-348 lerp overload |

LerpFunction's volume sampler eagerly evaluates second (111-139). This field
implements its scalar contract and does not claim native-volume equivalence.
Code and controlled fixtures are original. No decompiled source, JAR, assets,
registry datasets or foreign implementation enters product/build/runtime.
Prior accepted source exposure and provenance remain; no clean-room claim.

## Validation and remaining work

Admitted six gates: fmt6, strict world/integration Clippy; 21 affected world
cases per profile (old eleven density regressions, old full-underground four
external/one private, new cave four external/one private), plus one new actual
session case per profile. Eight unrelated lib and fourteen old session cases
are filtered. Source-derived exact names/counts and actual results belong in
`SLID_CAVES_CHECKS-20261023`. No DB7, full baseline, 390, native-volume,
comparator or Java/capture repeats.

New coverage includes scalar lerp endpoints/negative zero/subnormals/overflow,
lazy failure/work/topology, both choice-boundary neighbors, shared-prefix memo,
clipped 2/4 paths with failing caves, per-point and setup binding bounds,
23-key no-refund/Base separation, context/shape/seed refusal, three-seed
accepted-delegate equations over slide heights and signed coordinates, chunk
sign mapping and actual adjacent sessions at four altitude bands with seed and
aggregate late-failure preservation and no persistence.

No genuine Java oracle or new candidate/vanilla comparison covers this field.
Accepted V19 remains the seed0 origin diagnostic: 98,304 cells, 48,187 name
mismatches, 50,117 semantically unqualified, zero certified equal, different
generator/phase. Postprocessing, native bulk/interpolation, noodles, structures'
beardifier contribution, aquifers, biomes, surfaces, ores, features, structures,
other dimensions, final settings/default integration and parity matrix remain.
