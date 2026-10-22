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
