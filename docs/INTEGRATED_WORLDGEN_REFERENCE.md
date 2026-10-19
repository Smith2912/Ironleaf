# Reference custody and the next bounded world-generation experiment

Reviewed 2026-10-19 UTC (2026-10-18 local). **No vanilla world was generated,
exported or compared. Exact same-seed/version/dimension/settings parity remains
unimplemented and unqualified.** This work adds original Java SE numeric
primitives to the world crate and offline comparison infrastructure outside the
product/build graph. It changes no terrain rule or runtime profile. Synthetic checks must
never be relabeled vanilla results.

## Independently refreshed metadata and retained artifact evidence

Only bounded official JSON metadata was fetched in memory in this work; no JAR,
library, asset, registry dataset or implementation was downloaded/read/imported.
The web reader failed to open the two JSON URLs; ordinary HTTPS JSON retrieval
succeeded with a 15-second/request timeout and 1 MiB/response ceiling.

| Fact | Fresh verification in this work |
| --- | --- |
| [Official version index](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) | Its 26.3 entry now points to metadata SHA-1 `11f1aefe473eefba0af62e3286c33b692807b2eb`, updated `2026-10-13T06:43:38+00:00`. Retrieved index SHA-1 `f9e02be69ab99dcd2626c25fc4263cbe3276c285`; the index is mutable. |
| [Current official 26.3 metadata](https://piston-meta.mojang.com/v1/packages/11f1aefe473eefba0af62e3286c33b692807b2eb/26.3.json) | Retrieved bytes independently hash to that SHA-1; declares release 26.3, Java major 25, release time `2026-09-15T11:23:02+00:00`. |
| [Historical official metadata](https://piston-meta.mojang.com/v1/packages/702fe59163c6ee6578607daa85811d9bc9c7cc40/26.3.json) | Still retrieved and independently hashes to `702fe59163c6ee6578607daa85811d9bc9c7cc40`. Metadata identity changed; do not silently substitute the current document for earlier receipts. |
| Server descriptor in both metadata versions | Identical SHA-1 `33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c`, size **62,294,556 bytes**, [official server URL](https://piston-data.mojang.com/v1/objects/33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c/server.jar). No archive request followed. |

The outer server SHA-256
`d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64`
and embedded protocol 777/world data 5023 are inherited from the recorded
[M2 metadata verification](JAVA_26_3_DOSSIER.md), not independently rehashed or
read from an archive in this work. The separate
[next-package audit](WORLDGEN_PARITY_NEXT.md) reports rehashing existing Linux
reference files; that audit's executor owns its observed-file evidence. Neither
historical pins nor this tool locate or certify those files on the current
Windows host. An execution owner must rehash their exact server bytes immediately
before a separately authorized run and retain the receipt.

## Implemented offline admission tool

`scratch/worldgen-reference/admit_bundle.py` reuses the existing original
`scratch/worldgen-parity-plan/compare_fixtures.py` validator. It does not duplicate
the semantic comparator. The existing comparator can compare up to four chunks
per file, while its neighbor hashes alone cannot establish that the referenced
complete neighboring chunks were exported. This new layer admits separate
single-chunk fixtures and verifies primary neighbor links against actual complete
neighbor chunk semantics. It can then hand the independently admitted files to
the existing comparator in bounded pairs.

The trusted operator supplies a **reviewed external scope**, kept separately from
the producer-controlled bundle, and a capture receipt. A scope hash or an
`approval_reference` string is an identity check, not independent approval,
provenance, execution, resource-enforcement or legal-clearance evidence. The
operator must check the actual human authority and the reference/exporter origin.
The tool never starts a process, imports an exporter, opens a game archive, reads
arbitrary unlisted files, downloads anything or modifies fixture files.

The exact scope fields are:

| Field | Required contract |
| --- | --- |
| `schema` | `ironleaf-original-reference-scope-v1` |
| `approval_reference` | Nonempty pointer to independently verified task-specific authority, never an auto-created grant. |
| `reference` | Exact version, metadata SHA-1, actual server SHA-1/SHA-256/bytes and Java major; keys `version`, `metadata_sha1`, `server_sha1`, `server_sha256`, `server_bytes`, `java_major`. |
| `identity` | Entire existing comparator identity: release/protocol/data version, signed i64 seed, dimension, generator, settings SHA-256, generation flags and independently pinned registry SHA-256. |
| `vertical`, `heightmap_names` | Exact full release/dimension output range and complete required heightmap names, reviewed independently; a matching falsely narrow declaration remains insufficient. |
| `primary_chunks`, `exported_chunks` | Sorted unique chunk-coordinate pairs; up to four primary, up to 36 exported. Every primary's full 3×3 neighborhood must be exported. |
| `generation_order` | Every exported chunk exactly once, in observed requested order. This list does not prove internal release status/neighbor generation order. |
| `world_root` | Absolute, owned disposable reference-world path, frozen before execution; accepts absolute Windows or POSIX syntax. Its actual ownership/isolation is an external preflight gate. |
| `limits` | Positive integers `elapsed_seconds` ≤300, `heap_mib` ≤2048, `cpu_count` ≤2, `disk_bytes` ≤536870912, `export_bytes` ≤134217728. External sandbox must enforce process/disk/wall-clock limits. |
| `exporter_sha256`, `normalization` | Reviewed original exporter file hash; normalization exactly `ironleaf-original-fixture-v1`. |
| `tick_policy` | Exactly `generation-complete-zero-game-ticks`. The exporter must establish this observation boundary; startup/spawn generation followed by game ticks does not satisfy it. |

The receipt schema is `ironleaf-original-reference-receipt-v1`. Its exact keys
are `schema`, `scope_sha256`, `observed_reference`, `approval_reference`,
`world_root`, `generation_order`, `observed_limits`, `exporter` and `fixtures`.
`scope_sha256` is the existing comparator's canonical JSON SHA-256 of the reviewed
scope. Observed reference/authority/path/order must equal their reviewed values.
Every observed limit is a nonnegative integer no greater than its frozen limit.
These counters are external observations; this Python tool does not measure or
enforce a previously executed JVM's resources.

`exporter` has `path`, `bytes`, `sha256`; each fixture inventory record additionally
has `position`. All paths are canonical relative paths, distinct, regular files
under the supplied bundle root; traversal, backslashes, drive syntax, symlinks and
junctions are refused. Each file is read with its stated byte limit plus one and
hashed before parsing the **same bytes**, so re-reading changed fixture bytes
cannot bypass the hash. Each artifact is at most 16 MiB; admitted total is at most
128 MiB, checked before each read. Control JSON files are at most 256 KiB. JSON
duplicates, floating numbers/nonfinite values, depth and node violations refuse.
The input byte ceiling bounds parsing allocation; it is not a precise resident
memory guarantee. Unlisted bundle files are neither read nor admitted.

Each fixture must contain exactly its single declared chunk, full original
validator coverage, and the scope's identical identity, vertical range and
heightmap names. Existing self-hashed registry manifests must agree with the
independently pinned scope registry hash. Complete expected exported-coordinate
coverage is mandatory. The tool computes each neighbor digest from canonical
JSON of its complete chunk record **excluding only `neighbors`**, avoiding
circular neighbor hashes. Every primary's eight neighbor links must match these
digests. Neighbor chunks' own outer links are validated syntactically but are
not verified unless those chunks are also primary; no larger-radius coverage
or release generation-dependency proof is claimed. Exported byte accounting
includes the exporter and all listed fixture bytes and must equal the receipt.

After actual reviewed artifacts exist, run:

```text
python -B scratch/worldgen-reference/admit_bundle.py REVIEWED_SCOPE.json CAPTURE_RECEIPT.json BUNDLE_ROOT
python -B scratch/worldgen-parity-plan/compare_fixtures.py ADMITTED_REFERENCE_CHUNK.json ADMITTED_CANDIDATE_CHUNK.json
```

Exit 0 from admission means only receipt identity, custody and the declared
primary-neighbor coverage checks passed. Exit 2 means refusal. Comparison is
separate, and only matching finite complete fixtures can pass it. Neither tool
can prove the producer truthful or establish universal seed/setting parity.

## Validation

Six original synthetic test methods pass using:

```text
python -B -m unittest discover -s scratch/worldgen-reference -v
```

They cover an authored miniature 3×3 capture; tampered server/scope/seed/path/order
and exporter identity; noninteger/overrun resource counters; missing neighbor
coverage; truncation/hash errors; duplicate/path-traversal inventory;
malformed/duplicate/nonfinite/floating/oversized control JSON; and a rehashed
neighbor interior mutation that must still fail its primary's semantic link.
They create owned temporary roots and run no game, JVM, helper/exporter or native
reference. Inert synthetic exporter bytes are only hashed. The existing numeric
and comparator tests remain original evidence, never reference goldens.

The numeric extension additionally passed all **42 ironleaf-world tests**,
including eight numeric tests with three new floating test bodies. Execution
used the installed stable toolchain, offline, one compiler job and a separate
`target/worldgen-check` directory:

```text
cargo +stable test --offline -j 1 -p ironleaf-world --target-dir target/worldgen-check
```

## Next bounded oracle run: fully specified proposal, still blocked

Before any execution, finish and independently review an original exporter that
proves full coverage and the zero-game-tick boundary. Freeze complete canonical
state/property/biome mappings, all generation settings/pack identities, height
domain, heightmaps and the semantic encoding of every ancillary metadata domain.
The current fixture format accepts structured JSON without floats; an exporter
needs an explicit lossless typed encoding for NBT integer widths, float/double
bits, arrays and resource keys. Empty metadata lists must mean observed absence,
never unsupported extraction. No source/data import is implied.

The first proposed diagnostic is official **26.3**, the exact server artifact
above, **seed 0**, one reviewed overworld/default preset and pack/settings identity,
primary **[0,0]**, and the full exported 3×3 neighborhood with x/z in {-1,0,1}.
Request order is lexicographic x then z. Freeze the actual release dimension
height and settings from permitted independently verified facts before producing
the scope; they are deliberately not guessed here. A later independent fresh
world repeats reverse order under a separate scope and receipt. An observed
internal order difference is recorded rather than concealed by request order.

Proposed Linux-owned disposable root is
`/tmp/ironleaf-worldgen-26.3-seed0-origin-run001/world`, with a separate sibling
export root; it must be newly created by the authorized runtime owner after
absence/ownership checks. Proposed limits: **2 CPUs, 1536 MiB Java heap,
300 seconds total, 512 MiB world/scratch, 128 MiB admitted exports**. Enforce
an independently reviewed container process-memory/process-count ceiling, no
network/accounts/public listeners, read-only pinned inputs and exact owned-PID
cleanup. Existing runtime wrapper presence is not execution authority or evidence
that these limits are effective. This work did not invoke it.

There is no honest executable capture command yet: exporter, settings/registry
identity, zero-tick semantics, available runtime paths, sandbox enforcement and
task-specific execution/export authority are unresolved. The immediate bounded
action is to implement/review that exporter and scope, then obtain the exact
remaining run authority with those concrete artifacts. No blank/fabricated scope
or invented vanilla output is checked into this tree.

## Implemented numeric extension and remaining generation stages

Source review found `JavaRandom48` integer primitives and the explicitly original
coordinate-mixed random-column generator; no coherent noise, octave allocation
or release-specific random/noise implementation exists in `ironleaf-world`.
The smallest supported numeric extension is now implemented in
`crates/ironleaf-world/src/java_numeric.rs`: `next_float()->f32` and
`next_double()->f64` reuse the same existing internal `advance` stream and consume
exactly one and two draws respectively. Like `next_long`, these fixed-work
methods have no rejection loop, invalid arguments or independent draw-cap
parameter. Existing `next_int` transactional failure semantics are preserved.

The freshly read [Java SE 25 Random contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/util/Random.html)
specifies 24-bit float output and a double assembled from successive 26/27-bit
draws. Each numerator fits exactly in its destination significand; division by a
power of two is exact. Tests assert literal IEEE bits and final LCG states for
zero/low output, seed zero and a sign-bit-equivalent seed, and an algebraically
chosen predecessor giving float's maximum representable generated output.
Double vectors detect draw reversal and incorrect bit widths. A failed bounded
integer call and invalid bit request between floating draws preserve state.
The expected literals were derived from the previously documented integer
states and exact integer/fraction-to-exponent arithmetic, without a Java/game
oracle or external output corpus. This supersedes the current integer-only
numeric surface described by the historical M16 milestone.

The specification page displayed illustrative algorithms, including other
methods; no linked JDK/game implementation was inspected, imported or translated.
These methods do not identify Minecraft's chosen PRNG, seed splitting, call
sequence or noise algorithm. Actual noise implementation remains blocked on
the authorized release-specific family, stream and composition facts.

The unchanged parity blockers remain: actual release random families/streams and
floating operation order; noise/density graph and constants; terrain/caves/carvers;
aquifers/fluids; surface rules; climate/biomes; complete block/property mappings;
structure eligibility/placement/starts/references; decoration/ores/vegetation;
stage and neighbor dependencies; heightmaps/lighting/ticks/block entities and
other frozen ancillary state; exact generation-order behavior; and full-height
multi-chunk persisted/runtime capacity. The current 264-entry controlled slab and
display halo cannot represent this scope. No generic noise implementation or
passing finite sample closes these missing stages. Pumpkin remains reference
only; no Pumpkin implementation was inspected or imported here. Retained
provenance and third-party notices still apply; no clean-room or clearance claim.
