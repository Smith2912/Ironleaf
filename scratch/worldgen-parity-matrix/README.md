# Frozen comparison matrix

Original offline diagnostic runner for **already qualified complete fixtures**.
It reuses the unchanged `worldgen-parity-plan/compare_fixtures.py` validator and
equality contract. It starts no generator, exporter, game, JVM, network client or
compiler. Its tests use fictional synthetic fixtures. No genuine vanilla
comparison has been established by this package.

From the repository root:

```text
python -B -m unittest discover -s scratch/worldgen-parity-matrix -v
python -B scratch/worldgen-parity-matrix/run_matrix.py MATRIX.json BUNDLE_ROOT REPORT.json
```

Exit **0** means every admitted field in the frozen matrix matched. Exit **1**
means at least one field differed; the report retains counts and details. Exit
**2** means refusal, including missing files, identity or coverage errors. A
pre-existing report is preserved. On refusal the tool does not emit a partial
comparison report. A failed filesystem write may leave an incomplete new file;
that file is never a successful report.

## Inputs

The manifest is a strict JSON object with exactly `schema` and `cases`.
`schema` is `ironleaf-worldgen-comparison-matrix-v1`. `cases` contains one to 32
rows, sorted by unique `case_id`. Identifiers match
`[a-z0-9][a-z0-9._-]{0,63}`. Each row has exactly these fields:

| Field | Required value |
| --- | --- |
| `case_id` | Stable name for the independently selected scenario |
| `expected` | Exact `identity`, `chunk_positions`, `vertical`, `heightmap_names` from the frozen reviewed fixture scope |
| `reference` | Artifact record for the complete reference fixture |
| `candidate` | Artifact record for the complete original-generator fixture |
| `reference_receipt` | Artifact record for the separately reviewed reference capture/admission receipt |
| `candidate_receipt` | Artifact record for the candidate source/generation/export receipt |

Every artifact record contains exactly `path`, `bytes`, `sha256`. Paths are
canonical relative POSIX paths below `BUNDLE_ROOT`, with ASCII letters, digits,
dot, underscore, slash and hyphen only. Absolute paths, traversal, repeated
separators, backslashes, symlinks, Windows junctions and nonregular files refuse.
Size and SHA-256 must match the same bytes subsequently parsed. Repeated paths
must have identical declarations. Every read is charged against the total cap.

The two fixture files retain the existing `ironleaf-original-fixture-v1` schema
without modifications. Both pass its complete-field validator, and both must
match the independently frozen expected scope before comparison. A missing
chunk, sample, biome, heightmap, metadata field or neighbor link refuses. Nothing
is filled with air, a biome, an empty list or a default state. Differences in
seed, version, dimension, effective settings, flags, registry, coordinates,
vertical coverage or required heightmap names refuse as scope errors.

Receipts are hashed opaque bytes. Their contents and truthfulness are **not
authenticated** by this tool. A filename, digest or caller-supplied record is
not proof of vanilla origin, effective settings, zero ticks, legal access or
generation-stage attribution. Freeze the manifest before inspecting candidate
outputs and retain that ordering externally; the manifest digest cannot prove
when it was created.

Use the existing `worldgen-reference/admit_bundle.py` and its independently
reviewed scope to establish complete exported neighbor coverage before invoking
this runner. Neighbor hashes in fixture-v1 alone do not establish that complete
neighbor chunks exist. The matrix can group adjacent complete fixtures, but
does not reimplement the admission layer or certify generation dependency order.

The standard-server saved-state capture and partial observation schemas are
different contracts. They must not be relabeled complete, zero-tick fixtures to
pass this runner. The existing `vanilla-observation-compare` tool remains the
appropriate diagnostic for qualified partial saved samples.

## Results

The report is `ironleaf-worldgen-comparison-matrix-report-v1`. It records each
case, frozen artifact identities, expected scope, first difference from the
existing comparator and the following full-domain counts:

| Domain | `compared` | `different` |
| --- | --- | --- |
| `blocks` | Each complete local block coordinate | Unequal state identifiers under the same pinned canonical registry |
| `biomes` | Each native quart cell | Unequal biome identifiers; no expansion into block counts |
| `heightmaps` | Each of 256 columns for every required named map | Unequal values, with map name and index |
| `metadata` | Each of seven complete named metadata lists per chunk | Typed recursive leaf or structural differences; added/removed subtree or changed type counts once |
| `neighbor_links` | Each of eight declared links per chunk | Unequal link records; this is a linkage diagnostic, not proof of neighbor export |

Metadata difference counts can exceed their whole-domain comparison count.
They do not count real features or structures. A Boolean and an integer remain
different even where the host language considers their values equal. List order
and unknown metadata fields inside the admitted structured values remain
significant. Metadata values use the existing fixture's integer/structured JSON
contract; any lossless float/NBT representation must be independently qualified
before export.

The first 128 differences per case are retained in deterministic domain/chunk/
field order. Oversized individual values have an explicitly omitted preview
and a detail digest. `all_differences_sha256` hashes canonical newline-delimited
details for **every** difference, including omitted previews. The matrix digest
binds those ordered case digests. Counts are exhaustive over the admitted scope;
detail truncation does not reduce the count. Aggregate counts are case workload
totals: overlapping cases must not be presented as unique world coverage.

All equality claims are finite fixture claims. The report explicitly keeps
receipt authentication, generation attribution, genuine vanilla establishment,
complete exported-neighbor proof and universal worldgen parity unqualified or
false. Even a fully equal synthetic matrix proves none of those properties.

## Bounds

Control manifest: 256 KiB. Each fixture: 16 MiB. Each receipt: 256 KiB. Total
artifact reads: 128 MiB. Cases: 32. Serialized report: 4 MiB. The existing
validator also enforces its node/depth, up-to-four-chunk, full-height, metadata
and registry bounds. These are input/work limits, not an OS watchdog or a
promise of constant resident memory. Tests use owned temporary roots and no
reference execution.
