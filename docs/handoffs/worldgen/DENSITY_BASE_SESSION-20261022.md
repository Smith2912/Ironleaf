# Explicit base-density materialization into a resident session

This isolated additive successor starts at qualified
`8597d5c0b3b312961fb0d75025011021a4a7a474` on
`codex/density-base-session-20261022`. The frozen RandomState, RNG, noise,
construction and normalization modules are unchanged. The existing random-column
entry and playable/default selections are unchanged.

## Implemented seam

`DensityProgram` owns at most64 caller-defined nodes: finite constant, clamped
Y gradient, keyed existing normal noise with explicit double coordinate scales,
ordered scalar add/multiply, clamp and range choice. Children must precede their
parent; invalid roots, cycles/forward references, nonfinite parameters and
invalid bounds are refused before binding. Definitions are explicit caller
inputs, not a vanilla registry or an external language/compiler.

Binding walks declared noise nodes in order using existing
`WorldRandomState::noise`. A successful independent cache construction remains
cached and charged if a later key fails. Repeating that failed binding does not
charge its prior cache hits again. There is no fabricated multi-cache rollback.
The resulting exclusive bound owner cannot outlive or mutate its program or
substitute the random state. Point sampling uses existing cache hits with zero
construction credits. Each selected node is memoized once per point; a visit
budget and64-node maximum bound work and recursive depth. Runtime nonfinite
results are explicit refusal, not substitution.

`generate_density_chunk` samples in z/x/y order over caller-selected subranges
of `[-64,320)`, stages bounded f32 values and then canonical sparse snapshot
entries. Global chunk extents are checked before sampling. Seed, sample,
node-visit, entry, density-buffer and staged-entry storage limits are explicit.
Density strictly greater than zero chooses the caller's fill state; other finite
values choose its default state. IDs remain opaque caller states. This is an
explicit solid/air base stage without an aquifer or fluid materializer.

`generate_density_session_chunk` connects that stage to the existing
`WorldSession::creation_entry_capacity` and `create_snapshot` ownership path.
Successful installation creates a dirty resident with no persisted generation.
Resident, host-record, capacity, geometry, sampling or arithmetic failure leaves
the session unchanged. Sampling/generation never changes caller construction
credits; those belong to the earlier explicit binding phase. There is no
checkpoint, host-record replacement, save reset or default-path activation.

## Selected retained26.3 facts

The reference-first index/manifest were checked before relevant study. Selected
ordinary files under retained private reference commit
`70d6596173e53d4191e0b815ccc6f1af45bda098` were hashed and read in bounded
spans; selected hashes were bookended unchanged. Original Rust code and authored
tests were written from these finite behavior facts, with no source bodies,
JARs, assets, registry datasets or foreign implementation imported.

| Retained file under `net/minecraft/` | SHA256 | Selected behavior |
| --- | --- | --- |
| `world/level/levelgen/densityfunction/generator/NoiseFunction.java` | `ea998a476624fa31a9eb253d4d9d49c0a25bb72eb8d4c10d5693fc08de6a000d` | Scalar point method88–89 casts block coordinates to double before scales; returns float. |
| `world/level/levelgen/densityfunction/generator/GradientFunction.java` | `bf4c7d07ad526abf5f55d3cf607d36b45cb2f2852196396550fdc533aa9cd4a8` | Compile32–42 uses wrapped int range then float factor; clamped scalar90–93 clamps integer coordinate before relative cast/product/add. |
| `world/level/levelgen/densityfunction/op/BinaryFunction.java` | `fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea` | Scalar add440–442 preserves operand order; scalar general multiply550–554 returns positive zero for either left zero sign and skips right. |
| `world/level/levelgen/densityfunction/op/RangeChoiceFunction.java` | `c43c7fffa8ed0242fb388cbd37ad866bfab92d940c6b3a3987f4d5f8eac02072` | Scalar186–190 uses inclusive minimum/exclusive maximum and visits only the chosen branch. |
| `world/level/levelgen/densityfunction/op/ClampFunction.java` | `2a1f36611e671e12bd65196b68805fef6f4b89d243a639ebc862362c08776faa` | Scalar68–69 delegates float clamp. |
| `util/Mth.java` | `9fb5c751e4e199208b9e235f5a5c96886e757110cbdb1b644b6005d9a2e3a77c` | Float104–105 lower comparison then Java upper minimum; negative zero wins the upper zero tie. |
| `world/level/levelgen/densityfunction/DensityVolume.java` | `b30e7b027e6bad97c8f4b166d483c8a69367dc650c70cb447c88d7722c78c5ba` | Scalar materialization uses the y-fast/x/z indexing at34–35. |

The node operations target these selected scalar routes. They do not implement
the optimizing compiler, constant-multiply specialization, eager volume branch
evaluation, tiling modes other than clamped Y, interpolation, splines or native
buffer kernels. Per-point memoization and refusal/budget policies are original
Ironleaf policies. Their counters are not vanilla operation counts. No fused
multiply-add or reassociation is requested. Genuine Java numeric equivalence
and complete volume/compiler equivalence are not established by authored tests.

## Affected acceptance and validation

Seven new world tests cover graph admission, the64-node depth and98,304-cell
domain, authored float-bit/order/gradient/signed-zero edges, lazy unselected
noise, range boundaries, partial binding charges, exact existing-noise delegate
composition, adjacent negative chunks and bounds/seed/budget refusals. Three new
integration tests install density snapshots in actual sessions and verify dirty
ownership, neighbor coordinates, capacity/arithmetic failure atomicity and
byte-preservation of a preexisting record in an exclusively created test root.
These are component/synthetic tests, not genuine vanilla fixture comparisons.

At source handoff, tests, lint and compilation are **NOT RUN**. One authorized
invocation of the previously qualified Rust1.99 formatter completed with exit0,
limited to the six owned Rust files and `skip_children=true`. Fixture cleanup
now verifies its originally owned canonical temporary parent and exact exclusive
basename, and refuses symlink/reparse/non-directory or changed resolved paths
before recursive removal. The ten test cases are unchanged.
ROOT reviews the exact commit and assigns serialized compiler resources before
execution. Smallest proposed gates: the two new `density_generation` targets in
debug and optimized profiles, scoped formatting, and required warnings-denied
check/Clippy for changed world/integration crates. Reuse all unchanged foundation
qualification; no full330-test foundation rerun or new capture is needed.

## Remaining integration and parity

The genuine frozen origin diagnostic remains result SHA
`7984ce94f93da722ad9926f4e5625f1ef95645c18c05da333db61a94db4ab202`,
capture commit `10b4eb6ca84132812488978fe7eaaad51214fc0e`, candidate
`86017ccfbb6787c872b2d6a271a7eb4836fff7ac`:48,187 mismatches and50,117
semantically-unqualified cells; none reclassified equal. This new source has not
been compared with that capture and does not replace its candidate or domain.

The actual session entry is connected, while scheduler/default/bootstrap
selection, complete vanilla router definitions and settings, biome assignment,
aquifers, surfaces, caves, ores, vegetation, features, structures, heightmaps,
generation metadata, neighboring-chunk dependencies and remaining dimensions
are unfinished. No normal Overworld, full chunk status, complete terrain or1:1
parity claim follows. ROOT retains review, integration, publication, resources,
Railway and save custody; no release action is part of this source milestone.

## Shifted-XZ successor, source only

The next isolated branch `codex/density-shifted-xz-20261022` starts at accepted
`fcc10f7b559c116619af1182a8821ab1877d84c5`. ROOT accepted that base's six
actual gates: scoped formatting, strict two-crate Clippy, seven world tests in
debug/optimized profiles and three session tests in both profiles. Its acceptance
record SHA is `0a1437e271f8aaa801d51622c9d097e4649b5ed29df83d4cea0c83036df1f7ed`.
That qualification is reused, not rerun for unchanged behavior.

Only `density_program.rs`, its existing world/session test files and this handoff
change. `ShiftedXzNoise` adds two validated earlier child references while reusing
the existing bound keyed sampler and resource accounting. The selected retained
`NoiseFunction.java` above, scalar `ShiftedXzSampler` at138–144, was already
studied: X scales an integer coordinate as double, adds the X child's f32 result
promoted to double; Y scales its integer coordinate as double without an offset;
Z then scales and adds its promoted f32 child; the original noise sampler receives
those three doubles and returns f32. Child evaluation is explicitly X before Z.
This successor adds no shifted Y, generic warping interface, new registry, compiler
specialization, noise arithmetic or default-generator selection.

Four new world tests, all prefixed `shifted_xz_`, cover exact bits against the
existing keyed delegate at asymmetric offsets, non-unit scales, signed seeds,
negative/adjacent and precision-sensitive integer coordinates; ordinary
positive-scale zero-offset equivalence; key/cache reuse; malformed references,
nonfinite scales, missing definitions, X-before-Z failure order, finite-offset
overflow and visit budgets. One new similarly prefixed session test checks all
1,024 cells across two adjacent chunks against explicit shifted delegate samples,
and verifies that an arithmetic failure after a successful first sample and a
budget failure preserve the prior resident, entries and construction credits.
It also verifies no implicit persistence. Existing ten base tests are unchanged.

All expected compositions are authored delegate comparisons, not independent
Java numeric fixtures. No new genuine chunk comparison is claimed. The five new
cases, formatting, compilation and lint are **NOT RUN** at source freeze. The
future affected recipe should select only `shifted_xz_` within the two existing
`density_generation` targets (four world and one integration case), in debug and
optimized profiles, plus required scoped formatting/strict two-crate checks.
The accepted base, reference capture and diagnostic `7984...` remain immutable;
complete router definitions, biomes and remaining generation stages are still
unfinished.

## Normal Overworld temperature/vegetation successor, source only

The isolated `codex/normal-overworld-climate-20261022` successor starts at accepted
`b1b330f6f664f9afb7f0026ec91a4f997d5baaf6`. ROOT acceptance of that shifted-XZ
component is `c7c07ee87fc31762eb703f35d5b65e64a6e6f62f51b2433ebda8ba47cc359197`:
scoped format/strict Clippy and its four new world/one session cases passed in
both profiles. Those accepted checks remain reusable and unchanged.

`NormalOverworldClimate` constructs the real named
`minecraft:overworld/temperature` and `minecraft:overworld/vegetation` scalar
subgraphs, with their shared `minecraft:shift_x`/`minecraft:shift_z` behavior.
This explicitly selected type has no Nether/End, legacy, amplified/large-biome
or arbitrary registry options. Four density nodes and three noise definitions
fit the existing64/32 limits. It returns selected bound climate programs, not
biome IDs, a final terrain router or a complete chunk. Its caller may use the
existing explicit base-density session seam; the test doing so is a synthetic
connectivity fixture, never the normal generator's final density selection.

The only new scalar sampler routes are fixed ShiftA and ShiftB. ShiftA samples
the offset noise at `(double(x)*0.25, 0, double(z)*0.25)`; ShiftB at
`(double(z)*0.25, double(x)*0.25, 0)`. Each returns that f32 sample multiplied by
`4.0F` using ordinary constant multiplication, preserving its zero sign. The
existing shifted-XZ node then samples each selected channel with XZ scale0.25
and Y scale0. Binding reuses all three existing named cache owners in declared
order. Failed binding retains earlier successful charges/cache entries; bound
sampling adds no construction work or refund.

Finite original parameter preparation covers exactly these three definitions:

| Noise key | First octave | Modifiers, including trailing zero slots |
| --- | ---: | --- |
| `minecraft:offset` | -3 | 1,1,1,0 |
| `minecraft:temperature` | -10 | 1.5,0,1,0,0,0 |
| `minecraft:vegetation` | -8 | 1,1,0,0,0,0 |

The selected `createParity` path keeps normalization ENABLED. Its exact power
adjustment is8/15 for four slots and32/63 for six. First build the existing
unadjusted plan with that initial adjustment, retaining its ordered target sum,
deviation and modern factor. Derive the old factor, in the retained arithmetic
order, as `(1.0*0.5*0.3333333333333333)/(0.1*(1.0+1.0/(nonzeroSpan+1)))`.
The base-amplitude correction is old-factor divided by baseline-modern-factor
(or1 when that factor is zero). Multiply the correction by the power adjustment,
then construct a fresh existing unadjusted plan with that final initial amplitude.
Its final modern factor is recomputed. No LEGACY normalization factor is installed,
no quotient/product reassociation is introduced, and none of the qualified math,
RNG, normal-noise construction, cache or sampler modules changes.

These finite facts were read from the existing private reference, with ordinary
selected-file identity/hash checks and unchanged SHA256 bookends. No additional
reference execution/download or broad study was performed. Paths below are under
`net/minecraft/` at retained commit `70d6596173e53d4191e0b815ccc6f1af45bda098`.

| Retained file | SHA256 | Selected lines/facts |
| --- | --- | --- |
| `world/level/levelgen/NoiseRouterData.java` | `4685165d309bc7283043d740b0102441d9e6d600772d9e9d9828ac49fc4dc470` | 46–53,87–95: named fields, shared shifts and normal climate wiring. |
| `data/worldgen/NoiseData.java` | `99a637f00dafe4918c9058daf541e511db5c1b9a4e3a662b7b4e6f868f2594d0` | 11,21,76–84: the three finite parity definitions. |
| `world/level/levelgen/densityfunction/generator/ShiftNoiseFunction.java` | `a9193bdf265fabb242edd7b0b20fbda8da1f220f986767c0203e5dfaeda780fe` | 21–22,84–85,116: fixed coordinate/permutation and value factors. |
| `world/level/levelgen/densityfunction/DensityFunctions.java` | `8800f71812ca6039e33abba9bc88834a2e93a0d117b13ae72f65e2eca6ba4752` | 230–231: shifted2D has Y scale0. |
| `world/level/levelgen/Noises.java` | `4823b437fab8438f3931d33de01d53a3c5086db870e07375132372b5f443af52` | 13–14,22,81: literal normal-noise key identities. |
| `world/level/levelgen/synth/NormalNoise.java` | `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c` | 45–59,62–82,92–116,123–181,360–370: parity correction, ENABLED default and repeated final normalization. |

Four new world cases prefixed `normal_overworld_` check exact finite definitions,
source-equation double metadata and float weight bits, ShiftA/B permutation,
multi-seed named-field delegate composition at signed/boundary/precision-sensitive
coordinates, Y independence and missing/budget/partial-charge/cache-hit behavior.
One new similarly prefixed integration case checks1,024 selected field-derived
cells through actual session staging and a visit-budget refusal after a successful
sample, preserving the resident and construction charges. This is authored
composition evidence. Independent genuine Java climate numeric fixtures are
still absent. A guaranteed observable negative-zero sample from the real noise
inputs has not been acquired: the constant-multiply implementation preserves it,
but runtime coverage of that exact real-input case is not claimed. No test-only
runtime API or invented oracle was added.

At this source freeze, the five new cases, formatting, compilation and lint are
**NOT RUN**. Only the six assigned source/test/doc paths change. ROOT reviews and
coordinates any future formatter/check resources. Genuine block baseline7984,
its counts/coverage, prior accepted components, default activation, saves and
deployment remain unchanged. All other normal Overworld router fields, biome
assignment and remaining terrain/generation stages remain unfinished.

## Bundled normal shifted-noise geography inputs, source only

The isolated `codex/normal-overworld-router-20261022` successor starts at accepted
`bd1986e5ed07fc05b1bf18b1d2cf92de9fc416a5`. That climate component's ROOT acceptance
is `b8c84faf234f06220ef077835d9adfb1cf14529300a96435732698c7a4ed7ce9`: six gates,
four world/one integration case in both profiles. Its qualification remains intact.

`NormalOverworldRouterInputs` is explicitly partial. Six noise definitions and
eight nodes provide temperature, vegetation, continents, erosion, ridges and
folded ridges together, all using the existing shifts/state/cache/sampler owners.
Nonfolded fields visit three selected nodes per point; folded ridges visit four.
The existing64-node/32-definition caps do not change. The old three-definition,
four-node `NormalOverworldClimate` API and its selected rows stay unchanged.

The accepted parity preparation is extracted into one crate-internal helper,
without changing its arithmetic or adding a public generic mode. The old three
rows delegate to it as before. The three new finite rows also use that helper,
including baseline modern normalization, ordered old-factor/base-amplitude
correction and final modern-factor recomputation:

| Noise key | First octave | Modifiers | Adjustment | Nonzero span |
| --- | ---: | --- | --- | ---: |
| `minecraft:continentalness` | -9 | 1,1,2,2,2,1,1,1,1 | 256/511 | 8 |
| `minecraft:erosion` | -9 | 1,1,0,1,1 | 16/31 | 4 |
| `minecraft:ridge` | -7 | 1,2,1,0,0,0 | 32/63 | 2 |

The named density fields are `minecraft:overworld/continents`,
`minecraft:overworld/erosion`, `minecraft:overworld/ridges` and
`minecraft:overworld/ridges_folded`; density/noise key spellings are not conflated.
The first three use shifted noise at XZ scale0.25 and Y scale0. The folded field
applies exactly five ordered f32 operations to raw ridge: absolute value, add
`-0.6666667F`, absolute value, add `-0.33333334F`, multiply by `-3F`. Its finite
`RidgesFolded` node validates an earlier child and preserves the final ordinary
constant multiplication's zero sign. It does not use general Multiply's zero
shortcut, rational simplification, reassociation or fused arithmetic.

Only the seven assigned files change: shared-helper extraction in
`overworld_climate.rs`, new `overworld_router.rs`, the folded node in
`density_program.rs`, lib registration, new `tests/overworld_router.rs`, one new
integration case and this existing handoff. Qualified arithmetic, RNG,
normal-construction/cache/sampler modules and default paths remain unchanged.

Bounded relevant reads reused the retained source and hashes above, with
unchanged selected bookends: NoiseRouterData51–53/97–101/162–164
(`4685165d...`), NoiseData20/79–84 (`99a637f0...`), Noises15–16/21
(`4823b437...`), DensityFunctions (`8800f718...`), and BinaryFunction501–515
(`fd2c0f52825f13838de6fa2a04298d20ba566afa195fcac95a037e920fb80bea`).
The newly selected `densityfunction/op/UnaryFunction.java`, ordinary12563bytes,
SHA `05b148a56b783c81cf5e414a623013c2efbda6cfa1a020525ca3d57302544845`,
lines145–159 establishes the selected scalar Math.abs path. All files remain
in the private reference; no body/dataset/JAR/assets/dependencies are imported.

Four new `normal_router_` world cases cover metadata and weight bits for all six
definitions (including coverage of the extracted old-three-row helper), named
field delegate composition/Y independence across signed seeds and negative,
adjacent and precision-sensitive coordinates, fold symmetry/threshold neighbors,
observable constant-input negative zero and the small nonzero result at raw
ridge1, child/visit limits, missing-route and partial-cache charging. One new
integration case checks1,024 field-derived cells through the actual session seam,
with continents on one adjacent chunk, erosion on the other, and folded-ridge
visit exhaustion after a successful first sample preserving the prior resident.
This remains a synthetic connectivity fixture, not final terrain generation.
The earlier20 test cases are not scheduled for duplicate execution; the new
six-definition metadata case covers the actually extracted shared helper.

No independent genuine Java numeric oracle or real-noise exact-threshold fixture
is claimed. Negative zero from a scalar constant-input fold is directly covered;
that does not assert the actual ridge noise hits that exact threshold. The first
genuine block comparison and all its counts/limits remain unchanged.

At source freeze, formatting, compilation, lint and the five new cases are
**NOT RUN**. Future affected execution is one bundled new world target and the
single `normal_router_` integration case, both profiles, plus required scoped
format/strict checks. The other five integration cases are filtered. Blended3D
noise, spline/blending terrain fields, offset/factor/jaggedness/depth, caves,
aquifers, final density, biome assignment and complete generation remain missing.
No full-router/native/default activation, merge, deployment or save change occurs.

## Normal Overworld base3D package, source only

The isolated `codex/normal-overworld-base3d-20261022` successor starts at accepted
`11d8ce1965f1991cdb2c0a9c15f3d8386b504a9e`. Router acceptance
`0f869a4d15ac3241b08aeb14387c9811f670b22437ef1001b72f671c6eb789d1`
is preserved. Seven paths implement this substantive package: the additive
smeared/shared kernel in `perlin_noise.rs`, new `blended_noise.rs`, lib
registration, an additive integration generation entry, new world tests, one
existing integration case and this handoff.

`NormalOverworldBase3d` selects only the retained normal tuple
`(xzScale=.25,yScale=.125,xzFactor=80,yFactor=160,smearMultiplier=8)` and the
field name `minecraft:overworld/base_3d_noise`. It derives the existing seeded
world positional factory, then the direct `minecraft:terrain` MD5/Xoroshiro child.
No extra named positional fork or octave hash is introduced. Forty original
qualified Perlin constructors consume that one child sequentially: min16,
max16, main8. Each takes three double offsets and the complete256 suffix shuffle,
including bound1 and rejected words. The immutable layer view exposes selected
metadata for reproducibility without mutable state access.

The XZ/Y multipliers are `684.412*.25` and `684.412*.125`. Limit smear is
`(684.412*.125)*8`; main smear divides that result by160. Each group's frequency
starts at1 and halves in insertion order; its double value factor starts at
`.9999847412109375/(65536-1)` for each limit group, and `12.75/(256-1)` for main,
then doubles after each layer. Cast each layer factor to f32 only at insertion.
Smear is that group's double smear times its frequency.

Constructor credits explicitly count two world-fork words, one resource digest
and the actual supplied terrain-stream words. Direct supplied-stream construction
stages RNG/word credits; the normal seed adapter stages all three credit fields.
Only complete success publishes them and the forty-layer owner. There is no
shared cache installation or refund of earlier independently published owners.
Sampling is immutable and draws no random words.

Ordinary Perlin's wrap/offset/floor/fraction path remains unchanged. Its existing
cell kernel and gradient coefficient table are factored for reuse, with the same
old scalar X+Y then Z arithmetic. New smeared methods use the original unwrapped
scaled Y to choose the fudge limit: use it when it is nonnegative and below the
raw relative Y, otherwise use raw relative Y. Fudge is
`floor(limit/scale + 1.0000000116860974e-7D)*scale`, preserving the exact promoted
float epsilon. Gradient Y casts `(rawRelativeY-fudge)` to f32; fade Y casts the
unmodified raw relative Y. Positive finite scales and bounded fudge floors are
explicit admission; the complete fixed normal40-layer domain fits those bounds.
Current wrapping uses the existing next-down-of2^24 fast edge and period2^25,
verified against the retained version rather than an older release.

The selected scalar route retains X+Y then Z gradient grouping, main-first
sampling, float `main+.5`, clamp and lazy alpha0/1 endpoints. The selected volume
route retains XZ dot then Y, combines double scale*frequency before multiplying
block coordinates, evaluates main/choice then min/max eagerly, and accumulates
each layer as an ordered float contribution. It is not scalar materialization.
The implementation recomputes pure corner values per volume cell while preserving
the cached reference kernel's arithmetic grouping; no numerical equivalence with
the scalar route or independent Java execution is claimed.

Volume geometry is fixed width16 and caller-selected subranges of `[-64,320)`.
Full block extents, samples, forty-per-cell layer work, three-buffer peak storage
and late snapshot entry/storage caps are checked. Logical storage excludes Vec/
allocator overhead and the already constructed caller-owned sampler. Buffers
are staged, and `generate_base3d_session_chunk` reuses existing vacant-resident,
host-record and capacity/create_snapshot custody. Source failures publish no
partial resident or snapshot and sampling never modifies construction credits.
Sign materialization remains a caller-selected partial base stage, without an
aquifer, surface, biome, cave, final-density or full native chunk claim.

Eight selected behavior sources were ordinarily hash-checked and bookended at
the retained private reference. Paths are under `net/minecraft/`:

| File | SHA256 | Selected spans |
| --- | --- | --- |
| `world/level/levelgen/synth/BlendedNoise.java` | `800651ed2e30e800fc802181c11d431dfdf7e53e5c5a8175611b9a26db34c6eb` | 21–66,88–103: fixed parameters, sequential groups and blend construction. |
| `world/level/levelgen/RandomState.java` | `712f27706ff743e99e6d9306728f285e7762db7524767e85eba9d817fe9f5622` | 51–77: normal Xoroshiro factory and direct terrain child. |
| `world/level/levelgen/synth/SmearedPerlinNoise.java` | `baf4dbabee127013c608e90f738af1b9815c3a268eb7cab0b807f39f952c2802` | 31–55,78–142: raw/fudged Y, epsilon and volume grouping. |
| `world/level/levelgen/synth/NoiseStack.java` | `b46103fc2b61439e65dbd8a91c322d4044da4c31005c55fda940b600a41162f0` | 41–50,73–81,138–164: scalar/volume scales and ordered accumulation. |
| `world/level/levelgen/synth/PerlinNoise.java` | `32f898c412b407c44d1256f6c3e2f5e1d421974a0e4ee8f912bf502275472943` | 30–77: scalar interpolation/fade separation. |
| `world/level/levelgen/synth/GradientNoise.java` | `6c5f5d2206e0b3873df1340bfec45976bef055baf56187a4ad5ab6079bae8a2e` | 10,16–38,50–69: current wrap, constructor, gradient layouts. |
| `world/level/levelgen/densityfunction/op/LerpFunction.java` | `257cfa7688702e65f659a4c2355503be8f2bd43856aea43179838f3bb7e2aaef` | 203–228,264–267: eager volume and lazy scalar blend. |
| `util/Mth.java` | `9fb5c751e4e199208b9e235f5a5c96886e757110cbdb1b644b6005d9a2e3a77c` | 104–105,576–609: selected float clamp/lerp/smoothing order. |

Five new `base3d_` world cases cover nine retained original authored Perlin bit
vectors because that shared kernel actually changes; controlled independent
source equations for smear/surface-Y/epsilon and both route groupings; all forty
sequential constructor states/permutations/offsets/weights/draws and late rollback;
terrain key derivation and alpha endpoints/interior; own-route volume values,
negative adjacent chunks, split Y ranges and lower/upper slabs. A positive full-
height volume case computes all 98,304 cells and 3,932,160 layer samples with
finite values, checking own-volume-equation bits at six edge/interior cells in a
nonzero signed X/Z chunk. Full-height sample and layer-budget refusal bounds are
also exercised. This proves intended geometry only after execution; it is not an
exhaustive independent numeric oracle. One new integration case uses a bounded
seed0..7 fixture search for a positive right-cell, installs an actual native-volume
left snapshot, and forces late right entry-cap refusal after volume computation,
preserving the left resident/credits and creating no persisted record. This is
explicit synthetic connectivity evidence, not a vanilla comparison or fake oracle.

At source freeze all six new cases, formatting, lint and compilation are
**NOT RUN**. Future execution selects the new `blended_noise` world target and
only `base3d_` in the integration target (one selected/six filtered), debug and
optimized, with required scoped formatting/strict checks. Previous unaffected
cases and foundation suites are reused, not rerun. Scalar and volume are each
compared with their own source-equation route, never assumed interchangeable.
Independent genuine Java base3D numeric fixtures are still missing. Genuine
baseline7984 and all its counts/coverage remain unchanged. Legacy modes, full
router/spline/blending fields, biomes, final density and all remaining generation
stages/default activation/deployment/save changes remain outside this component.
