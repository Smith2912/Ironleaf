# Vanilla 26.3 generation parity: inventory and qualification boundary

Reviewed against the current original source on 2026-10-18. The user requires
1:1 generation for the same seed and pinned vanilla version. **This requirement
is not implemented or qualified.** The controlled-chunk gameplay integration is
an independent milestone. A loaded, editable synthetic chunk, compatible packet
encoding, an Anvil reader/writer, or matching a few terrain samples cannot close
this acceptance gate.

## Existing work to reuse

| Existing source/evidence | Reusable behavior | Parity limitation |
| --- | --- | --- |
| `crates/ironleaf-world/src/java_numeric.rs`, `tests/java_numeric.rs`; `docs/M16_GENERATION.md` | Bounded JavaRandom48 seed transform, integer draws, signed long composition, floor division/modulus; hand-derived numeric boundary fixtures | Narrow Java SE numeric agreement does not establish which generators, streams, calls or floating-point operations vanilla 26.3 uses. |
| `crates/ironleaf-world/src/generation.rs`, `tests/generation.rs` | Original deterministic 256-column generation, checked signed coordinates, staged snapshot, sample/draw/entry caps | Explicitly original rotation/multiply coordinate seed mix and random column heights; no vanilla noise or terrain algorithm. |
| `crates/ironleaf-integration/src/generation.rs`, `tests/generation.rs`, `tests/session_generation.rs` | Complete generated editor/session admission; bounds before allocation; reject occupied/corrupt host records; dirty ownership and explicit checkpoint | Safe installation plumbing; generated block states remain caller-selected opaque values. No vanilla data or algorithm. |
| `crates/ironleaf-integration/src/generation_jobs.rs`, `tests/generation_jobs.rs`; `docs/M18_GENERATION_JOBS.md` | Bounded job admission/staging/commit/cancel, credits, retained failed stage and custody | Synchronous original generation, not a release-specific chunk-status graph, background scheduling or neighbor dependency implementation. |
| `crates/ironleaf-world/src/flat.rs`, integration flat initialization, `crates/ironleaf-playtest-host/src/assembly.rs` | Active controlled-chunk bootstrap, explicit state mapping and finite starter slice | Current fresh runtime builds the origin chunk as a one-layer slab at y=0 with air elsewhere; BootstrapSpec seed=0 is protocol/bootstrap metadata, not execution of vanilla seed-zero generation. |
| `crates/ironleaf-playtest-host/src/world_session.rs` | Strict saved-world load, retained dirty checkpoint custody, refuses unsupported saved mappings and absent supported spawn | Deliberately does not regenerate missing or incompatible data. Current terminal world cap is 264 non-default entries; this cannot admit a general full-height vanilla chunk. |
| `crates/ironleaf-java/src/chunk_builder.rs`, `chunk_semantics.rs`; `docs/CLIENT_LOADING_NEIGHBORS.md` | Bounded chunk/heightmap/light encoding and finite client loading evidence | Projection/serialization does not produce terrain, biomes, lighting simulation or features. Eight empty display neighbors are not generated neighboring terrain. |
| `docs/WORLDGEN_REQUIREMENTS.md`, `M16_GENERATION_INTEGRATION.md`, `M17_SESSION_GENERATION.md` | Prior source ledger, original policy boundaries, unresolved algorithm/data/authorization requirements | These documents explicitly preserve the release-specific parity gaps; historical compile/source-review assertions must not be relabeled runtime parity proof. |

Prior original generation commits found in local history are `b45addff`
(numeric primitives/original columns), `2e0a2a3c` (session admission), and
`4cc08ffa` (bounded scheduling). Their implementations are already present in the
current checkout; there is no need to reconstruct or cherry-pick them. A read-only
local branch/history inventory found no additional vanilla 26.3 generator to wire.
This is a local-source inventory, not proof about unavailable external work.

## Exact parity gaps

| Required domain | Current evidence | Missing release-specific implementation and oracle |
| --- | --- | --- |
| Version, seed and settings identity | Client 26.3 protocol evidence exists; caller i64 seeds exist in original generator | Authoritative server release/artifact identity, world format/data version, seed conversion including text seeds if in scope, dimension/generator preset, enabled packs/feature flags, settings and registry identities. Pin the server and settings independently of the client label. |
| Numeric/random stream behavior | Narrow integer JavaRandom48 helpers | Actual release PRNG families and stream splitting/seed derivation, integer and floating operation order, overflow/conversion rules, noise permutations and octave allocation. |
| Terrain and caves | Original random columns only | Exact density graph, interpolation/noise sampling, terrain shaping, caves/carvers, aquifers/fluid decisions and surface rules, with their constants and authoritative permitted data. |
| Block states | Two-state runtime mapping | Complete release state identity including property values; canonical names/properties for comparison and verified numeric mapping only for packet projection. Unknown states must fail, never collapse to air. |
| Biomes | Explicit single bootstrap biome ID | Exact climate/biome routing and sampling, vertical biome resolution, dimension settings and full permitted identity mapping. |
| Structures and features | None in original column generator | Eligibility/placement salts and spacing, starts/references, geometry, stage order, decoration/ores/vegetation, block entities and neighbor dependencies. No declaring a feature absent to make a comparison pass. |
| Chunk boundaries and generation order | Coordinate-deterministic original columns, signed-coordinate/custody fixtures | Vanilla neighbor/status radius and stage dependencies; features crossing faces/corners; generation-order equivalence and negative/large coordinate behavior. |
| Generated ancillary state | Packet heightmap/light semantics only | Release heightmaps, fluid/block ticks, block entities, structure metadata, lighting and other generated state where applicable to the frozen output contract. Distinguish generation output from later random/game ticks. |
| Persisted-world semantics | Original strict snapshot/checkpoint ownership | Exact target admission/storage representation and capacity for full chunks and required neighbors; no silent regeneration/overwrites. File-format compatibility alone is insufficient. |

No admitted vanilla generation golden-output corpus or running differential
qualification was located. Existing authored terrain and Java numeric fixtures
are internal tests, not captured vanilla outputs. This inventory neither fetches
nor imports reference code/data and does not run a game, Java, helper or reference
process. It does not authorize any such later action. Existing provenance,
permissions and third-party notices continue to apply; no clean-room or legal
clearance claim is made.

## Reviewable differential fixture contract

The next qualification owner should freeze this contract before collecting any
reference result. These are requirements for future artifacts, not invented
fixtures or a runnable parity result.

Each corpus manifest must contain the exact reference server hash/version and
invocation environment, settings/pack identities with hashes, signed 64-bit seed
and its derivation, dimension/preset, coordinate list, generated status/stage,
neighbor generation sequence, tick/freeze policy, extractor identity/hash,
normalization schema/version, provenance/permission and per-artifact byte/hash
inventory. Record the Ironleaf candidate SHA and settings separately; do not use
Ironleaf output as the reference oracle. A client archive pin does not supply the
server generator identity.

Compare complete chunk contents for every admitted fixture:

- Canonical block name and sorted property map at every x/y/z in the exact frozen
  vertical domain, including air and fluids; strict bijective state mapping.
- Canonical biome identity at every required native biome sample position,
  without rounding all biome samples to block-column values.
- Named heightmaps and required generated ancillary state, including block
  entities and relevant fluid/block scheduled data. Explicitly enumerate any
  excluded volatile fields; the generator owner must justify that they cannot
  hide a generation mismatch.
- Structure starts, references and cross-chunk feature results, using semantic
  normalization for permitted serialization differences. Do not compare only
  compressed region bytes or lossy rendered images.
- Neighbor face and corner regions, plus the complete chunks that contain them.
  A seam check alone misses interior and cross-stage differences.

The comparator must reject missing chunks, duplicates, unknown/missing properties,
unrecognized states/biomes, mismatched settings, wrong stages, truncated outputs
and size/resource overruns. It must report first differing world coordinate and
semantic value, mismatch counts by domain, bounded examples, and an overall
failure. Its own tests must inject one mismatch in each compared domain, including
air, fluids, biome height, neighbor features and metadata, and verify rejection.
No pass by tolerance, averaging, palette-ID coincidence or silently skipped field.

Use finite owned fixture roots and declared byte/chunk/work/deadline limits;
compare one bounded artifact at a time. Never lower coverage by silently truncating
a larger chunk or relaxing the existing service profile. A parity harness belongs
outside the active product/build graph until its input admission is reviewed.
An original candidate comparator is now provided under
`scratch/worldgen-parity-plan/`; its format is a reviewable original fixture
contract, not an adopted vanilla export format. Its synthetic tests verify exact
comparison and refusal behavior only. The reference exporter, actual goldens,
release-specific canonicalization and original parity generator remain missing.

Run bounded original tests from the repository root:

```sh
python -m unittest discover -s scratch/worldgen-parity-plan -v
```

When independently admitted artifacts actually exist, invoke:

```sh
python scratch/worldgen-parity-plan/compare_fixtures.py EXPECTED.json ACTUAL.json
```

Exit 0 reports equality of those admitted fixtures only, exit 1 a semantic/input
identity mismatch, and exit 2 invalid/incomplete input. Six original tests passed
on 2026-10-18, including mutations in all compared domains, truncated/missing
components, wrong identities, aliases, duplicate keys, non-integer numbers,
invalid JSON, depth bounds, oversized files and nested JSON boolean/integer drift. No vanilla golden was tested.

The candidate requires literal version 26.3, protocol 777 and data version 5023
from the task's pinned contract. It requires exact seed, dimension/generator,
settings hash, generation flags (structures, bonus chest, feature flags and enabled
packs), and a self-hashed bijective registry manifest. Self-hashing establishes
internal identity only: the qualification owner must independently pin expected
settings/registries and verify these version values against the admitted server.
The two files must contain identical manifest identities to compare equal.

Its complete coordinate checks cover every block/air/fluid position within the
manifest's explicit vertical domain and every native quarter-resolution biome
sample, all declared heightmap columns, seven required generated metadata domains
(structure starts/references, features, block entities, block/fluid ticks, lighting),
and eight face/corner neighbor stage/digest identities. Record arrays have canonical
order and no duplicate coordinates. It rejects unrecognized component names and
registry keys, missing chunks and missing fields. Metadata is exact recursive
comparison within original structured JSON values; a reviewed vanilla exporter
must still define canonical records and prove that empty lists really mean absence.
The first difference reports its component/index path. Neighbor hashes likewise
need independent export verification, not caller-invented values.

Bounds are 16 MiB per input, four chunks, at most 512 vertical blocks, bounded
coordinate ranges, mapping/list/string sizes, two million parsed nodes and depth
20. File bytes are bounded before parsing and a bounded read prevents growth from
bypassing a stat check; JSON parser allocation is bounded by admitted bytes, not
claimed as a precise process-memory ceiling. Coordinate coverage sets are formed
only after exact size/range checks. Tiny authored test domains are synthetic;
a future overworld fixture must independently pin its actual full release height.
The tool cannot discover an omitted real-world domain by trusting a falsely narrow
manifest. No passing fixture count or narrowed manifest establishes 1:1 generation.

## Parent-owned qualification sequence

1. Keep the immediate controlled-chunk integrated action regression separate.
   Preserve current authentication, ground-only authority and railway60 quotas.
   Do not swap the slab for original random columns or advertise vanilla parity.
2. Freeze the exact 26.3 server/dimension/settings scope and resolve permitted
   finite specification/data inputs. Verify reference artifact identities and
   obtain the exact runtime/export authority required by the reference handoff.
   Existing offline original-test permission does not authorize a vanilla oracle.
3. Reuse existing numeric and staged custody modules where their contracts match;
   implement the missing original release-specific generation stages behind a
   separate bounded API. Review stage order, random streams, neighbors and data
   provenance before runtime integration.
4. Collect immutable independent goldens under the approved reference owner and
   separate custody; build and independently review the strict comparator.
   No source/archive/asset/dataset import into product or runtime is implied.
5. Start diagnostic cases at signed seeds including zero/extremes, positive and
   negative chunk coordinates, origin/axis/corner boundaries, separated climate
   regions, vertical extremes, structures, caves/aquifers and feature crossings.
   Add reversed/permuted chunk order and restart/persistence comparisons. Select
   exact fixtures from the frozen version facts; do not invent known structures
   or assert coverage from coordinate count alone.
6. Qualify each stage and combined output with explicit matched/mismatched domain
   counts and retained diffs. Passing finite cases means only those cases passed;
   broad 1:1 support additionally needs complete algorithm/data/stage coverage,
   independent review and unresolved-gap accounting. Any mismatch blocks parity.
7. Only after a reviewed candidate and sufficient scope/capacity qualification,
   propose runtime wiring and exact approval for deployment. Current 264-entry,
   single-editable-chunk profile and display-only halo cannot silently become a
   multi-chunk full-height generation service.

## Validation of this inventory

Read-only source/docs and local Git-history inspection only. The paths and original
seed policy above were checked directly. No product sources, dependencies,
lockfiles, runtime configuration, ownership or authentication changed. Six bounded
original Python comparator tests passed; no game, Java, reference or native
execution occurred. This workstream changes documentation and a separate
offline comparison candidate only; no active product/build graph changes.
