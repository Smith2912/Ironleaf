# Candidate snapshot observations

This original offline adapter connects the existing Rust `ILCS` snapshot decoder
to the existing partial observation comparator. It supplies the candidate side;
it does not implement a vanilla generator or create reference fixtures.

The Rust example reads an original snapshot and exports only exact numeric
position/default/entry values. It uses `decode_snapshot`, preserving signed
coordinates, unsigned state IDs, sparse order and explicit defaults. It does not
interpret a semantic registry, phase or seed. Input is capped at 1,310,744 bytes
and 131,072 entries; output at 16 MiB. Inputs and output ancestors must be regular
and unlinked. Output creation is exclusive, with plain nonreserved ASCII filename.
No existing world, save or file is changed. No new dependency is added.

After the installed toolchain and compiler slot are allocated, build/test the
example offline. Its invocation is:

```text
export_snapshot_observation INPUT.ilcs SNAPSHOT_VIEW.json
```

Freeze a separately reviewed receipt binding the actual original source/binary,
command, ILCS input hash, exported-view hash and observed generation phase. The
Python adapter does not execute that binary, duplicate its binary decoder or
authenticate this custody chain. Merely supplying ILCS-looking bytes and a view
does not prove they correspond. Both the source and view are retained by exact
size/hash, and linkage authentication remains explicitly false in its receipt.

## Export manifest

`export_observation.py MANIFEST.json BUNDLE_ROOT OBSERVATION.json RECEIPT.json`
reads a strict `ironleaf-candidate-observation-export-v1` manifest with exactly:

| Field | Value |
| --- | --- |
| `domain` | Artifact record for the existing `ironleaf-partial-domain-v1` frozen sample contract |
| `scope` | Artifact record for the candidate scope described below |
| `mapping` | Artifact record for the complete supplied state mapping |
| `snapshots` | One to 36 sorted unique rows containing `position`, `snapshot`, `view`, `exporter_receipt` |

Artifact records are `{path, bytes, sha256}`. The reused matrix custody helper
checks exact bytes, canonical paths, linked ancestors, conflicts and its 128 MiB
total read bound. Source snapshot maximum is the Rust input cap; view/domain
maximum 16 MiB; mapping/scope/opaque exporter receipt maximum 256 KiB. The manifest
is at most 256 KiB. JSON duplicate keys, floats, nonfinite values and tree bound
violations refuse. Existing original helper code is pinned after LF normalization.

Scope fields are exactly `schema` (`ironleaf-candidate-snapshot-scope-v1`),
`identity`, `vertical`, `snapshot_semantics`, `qualification_sha256`, `provenance`.
Identity must exactly match the effective seed/version/protocol/dimension/
generator/settings/packs in the frozen domain. Vertical is an explicit half-open
signed interval of at most 512 blocks. Snapshot semantics must be explicitly
`original-ilcs-sparse-default-within-vertical-v1`. Its qualification digest binds
the independently reviewed claim that the original snapshot's sparse default
applies within that observed interval. The tool cannot establish that claim.

Only a separately qualified `generation-snapshot` with provenance kind
`original-generation` and domain relation `generation-versus-saved` is accepted.
Provenance has the existing `kind`, `source_sha256`, `receipt_sha256` fields.
An arbitrary persisted edited snapshot is not automatically a generation snapshot.
Neither the flat yard nor the original approximate random-column generator may
be relabeled a vanilla noise generator to satisfy identity checks.

Mapping fields are `schema` (`ironleaf-candidate-state-mapping-v1`),
`identity_sha256` (existing canonical identity digest), `qualification_sha256`,
and `states`. Up to 4,096 sorted unique rows contain `state`, `name`, `properties`.
Every default and explicit state in every supplied view must be mapped, including
states outside the requested samples. Aliases refuse. Each property map must be
complete and independently qualified; the adapter does not resolve compact IDs,
expand default properties, consult a registry or certify the supplied receipt.

## Observation and custody

Inside a supplied chunk and the frozen vertical interval, actual explicit entry
values take precedence over that snapshot's explicit default state. Negative
coordinates use Euclidean block/chunk partitioning. Outside the interval a sample
is `excluded`; absent chunks are `missing`. Biomes are always `unmeasured`, since
the current original snapshot has no generation biome field. Missing storage is
never silently interpreted as air or a default biome.

The observation file is exactly `ironleaf-partial-sample-observation-v1`, ready
for the unchanged `vanilla-observation-compare/compare_observations.py`. Its
separate custody receipt binds the observation bytes, input hashes, declared
height interval/chunks, qualification digests and sample statuses. It explicitly
does not authenticate origin, raw/view linkage, semantic defaults, generation
attribution or vanilla parity. This pair remains a finite diagnostic.

Exit 0 means both outputs were written; exit 2 means refusal. Existing outputs
are preserved. Both destinations are checked before exclusive creation. A race
or I/O failure can leave a new incomplete pair; it is not a successful export.
Validate the receipt's observation hash before consuming it. No atomic two-file
transaction or crash-durability claim is made.

The Python tests use owned temporary roots and original fictional values only.
They do not execute Rust, the game, a JVM, a reference capture or the network.
Rust compilation, actual CLI tests and source qualification are recorded
separately for the exact commit. No synthetic result is a genuine vanilla result.
