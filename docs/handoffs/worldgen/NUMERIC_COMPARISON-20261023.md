# Offline numeric390 comparison entry point

This original Python tool fills the missing comparison step identified in the
accepted `43d8f300` custody handoff. It reuses the existing strict numeric
consumers; it implements no noise arithmetic, producer, reference execution,
runtime authorization or signature system. No official390 dataset or accepted
official receipt currently exists. This package does not establish vanilla
generation parity.

The isolated branch is `codex/numeric-comparison-20261023` in
`numeric-comparison-candidate`, based on accepted original producer commit
`920ddbeffdffaea697b9d757c6562a1658e89836`. Exclusive changed paths are
`tools/numeric-comparison/compare_numeric.py`, its focused test file, and this
handoff. The frozen official worker, helper, Rust source, accepted outputs,
V19 evidence, live world and other owners' files remain untouched.

The current AGENTS, coordination pointer/ledger and retained reference index and
manifest were read first. Existing facts remain Minecraft Java26.3, protocol777,
DataVersion5023 and Java25. No additional reference body study was needed for
this data-only comparison. The private reference route and its explicit
execution boundaries remain in force; no reference material is imported here.

## Entry point and inputs

The command is local and offline:

```powershell
python -I -S -B tools/numeric-comparison/compare_numeric.py `
  --plan C:/owned/comparison-plan.json `
  --plan-sha256 <externally-pinned-plan-sha256> `
  --consumer-root C:/existing/OFFICIAL_NUMERIC_PROBE_RUNTIME_CANDIDATE_R2-20261022 `
  --report C:/owned/new-comparison-report.json
```

The command is a recipe template, not permission to execute an actual reference
comparison. ROOT must select the plan and receipt hashes independently of the
untrusted streams. The tool cannot authenticate ROOT, human consent or artifact
origin cryptographically. Hash equality binds selected bytes; it is not an
authority grant. The proposed future receipt adapter below is data syntax only,
pending ROOT's actual acceptance after a real approved execution.

`load_consumer(root)` hash-checks and loads only the two existing original
Python files, without editing or vendoring them:

| File | SHA256 |
| --- | --- |
| `numeric_consumer.py` | `43ce804f67d29c157c07893ab734de0a54dcc26f0ccdfbe2adcb5d0ee91609b8` |
| `numeric_config.py` | `6637a0bbee7d18fd65e3b4c87028fd6e41492001b0a47bede4da60602d7d729a` |

The shared domain is
`ada1de7527cb082c6fba654e3fafd39a545cee374d1c82fac512b244c8273709`.
The tool calls existing `validate_original_vectors` and
`validate_vectors(raw, expected_binding, custody)`; it does not duplicate those
stream parsers. Temporary registration of the pinned config module is restored.
Neither original producer nor Java helper is run or classloaded.

The exact plan keys are `schema`, `mode`, `comparator_sha256`, `domain_sha256`,
`original_source`, `expected_official_binding`, and `files`. The schema is
`ironleaf-numeric390-comparison-plan-v1`; mode is `reference` or `synthetic`.
`original_source` has exactly `head` and `tree`. `expected_official_binding` is
the existing strict consumer's exact object: purpose, source scope, JRE tree,
run token, human record, outer JAR, helper/source, classpath manifest and domain.
Expected identities are never learned from a stream or custody report.

`files` has exactly these six roles. Each value has exactly `path`, `bytes` and
`sha256`. Relative paths resolve against the plan's directory; local absolute
paths also work. UNC/network paths, symlinks/reparse components, nonordinary or
empty inputs, duplicate resolved input paths, wrong hashes and input changes
during the read are refused. Each input is at most128KiB. The comparator checks
ordinary-file metadata before opening; where available, no-follow/nonblocking
flags also prevent a replaced FIFO from blocking the reader.

| Role | Meaning |
| --- | --- |
| `original_vectors` | Exact retained original390 stdout |
| `original_acceptance` | ROOT's original acceptance record |
| `original_extractor` | Actual original extractor seal named by that record |
| `official_vectors` | Future approved official390 JSONL |
| `official_custody` | Future actual strict-consumer custody object |
| `official_acceptance` | Future independently selected ROOT receipt |

Reference mode binds the already accepted original source, tree, receipt,
stdout, sample rows and binary identities. It cross-checks extractor, stdout,
rows, source, domain, counts and execution guards against that chain:

| Identity | Accepted value |
| --- | --- |
| Original source | `920ddbeffdffaea697b9d757c6562a1658e89836` |
| Original tree | `837a8854952a38c7da13348e2d73bb92d1a6e136` |
| ROOT receipt | `54c8587a182ff07642b3558673865eb090e8a680d7bc97b3a85cc8d438bce5e0` |
| Stdout | `79f6f2ebb3bef55727e1bfef51fece344abbaf3ac109c0f5650dc35560c72417` |
| Sample rows | `de60a430186c8d8529c420a422ea5b9142f7fb95ae167e97402fb1c8554fd2e6` |
| Binary | `2f2fe583979bd41d3c1b8a11eb3acf2b8c036d67917a28c01b04b085ed072c69` |

The accepted original binary need not be rebuilt or rerun. Its historical
identity is bound by the existing receipt; this tool makes no fresh executable
custody or launch claim.

## Proposed official receipt adapter

ROOT specified exactly eight fields for the future data-only receipt:

```json
{
  "schema": "ironleaf-root-accepted-official-numeric390-v1",
  "status": "ACCEPTED_OFFICIAL_NUMERIC390",
  "source_binding": {},
  "vector_sha256": "<actual-vector-sha256>",
  "rows_sha256": "<actual-390-sample-lines-sha256>",
  "custody_sha256": "<actual-custody-sha256>",
  "root_evidence_sha256": "<independently-accepted-root-evidence-sha256>",
  "actual_run_identity": "<actual-execution-identifier>"
}
```

`source_binding` must equal the externally selected expected object, including
the exact run token, source and human-record hashes. Vector and custody hashes
must match the selected input bytes; row hash must match the strict consumer's
result. `root_evidence_sha256` is a nonzero lowercase64-hex digest and the actual
run identifier is nonblank printable ASCII of at most256 characters. This
tool does not issue such a receipt or claim one exists today. Missing, null,
unsupported, replayed or mismatched receipts/vectors refuse reference mode.

ROOT's external acceptance must already establish the real execution, trusted
source/JRE/JAR/helper/classpath/domain, writer quiescence, cleanup and export
chain. Reusing a V19 chunk receipt as numeric390 proof is not supported.

Synthetic mode uses distinct synthetic receipt schemas and an explicit true
`synthetic` marker. Its official-shaped fixture adapter has status
`SYNTHETIC_FIXTURE_ONLY`. It cannot silently fall back from reference mode or
promote its result to genuine reference evidence. The positive future-adapter
syntax test uses authored data only and produces no reference-origin report.

## Output and refusal contract

Only after both strict consumers and receipt bindings succeed does the tool
compare exactly390 ordered raw32-bit hex strings: five signed seeds, six points,
seven named values followed by six raw values. The fixed domain is reused,
including its negative/large coordinates. Signed zero and single-bit changes
remain mismatches; there is no floating-point tolerance or decimal conversion.

`ironleaf-numeric390-comparison-report-v1` is deterministic ASCII JSON plus LF,
at most512KiB. It includes:

- The exact plan, comparator/consumer/config and six input identities.
- Original source/tree, fixed domain, expected official source binding, actual
  receipt run identifier and root-evidence hash, and both sample-row hashes.
- `evidence_mode` (`synthetic` or `ROOT-receipt-bound`) and an explicit synthetic
  boolean. `genuine_origin_independently_proved_by_tool` and
  `full_worldgen_parity_proved` are always false.
- Exactly390 accounted comparisons; equal/mismatch totals and counts by family,
  field and seed; first mismatch and all mismatching tuples with index,
  family/field/decimal-string seed/X/Y/Z and original/reference raw bits.
- The number of unexplained mismatches and explicit scalar-only scope limits.

Counts by family sum to210 named and180 raw values; each field has30 values and
each seed78. Invalid or missing evidence is a refusal, not an equal/mismatch
classification. Matching all390 values would prove only this sampled scalar
agreement under the external receipt trust boundary. It cannot establish native
volume equivalence, generated chunk/block/biome/heightmap/metadata agreement or
complete terrain, caves, aquifers, features, structures or dimension parity.

The report path is a new local ordinary filename under an existing unlinked
parent. Reserved/device names and existing files are refused. Publication uses
exclusive creation; an I/O failure preserves any new partial file as failure
evidence. No original input or existing output is overwritten or deleted.

Exit0 means a complete report with zero bit mismatches; exit1 means a complete
report with mismatches; exit2 means invalid evidence or output refusal. The CLI
writes a bounded refusal JSON to stderr for exit2. A publication refusal reports
whether comparison already occurred and always says no report was published.
Argument syntax errors also exit2 through argparse. No authority is inferred
from the exit code.

## Validation and handoff

Final local command:

```powershell
python -I -S -B -m unittest discover -s tools/numeric-comparison -p test_compare_numeric.py -v
```

All25 new focused tests passed in0.545seconds, including actual CLI exits0/1/2.
They cover malformed/duplicate JSON, missing/duplicate/reordered tuples,
source/domain/input pins, stale run/source/human-record bindings, swapped origin
streams, missing/null receipts or vectors, exact bool guards, helper/classpath
custody, source-before-execution hashing, ordinary local inputs, report limits
and exclusive output. Raw comparisons retain signed-zero and single-bit
differences and account for all fields, families and seeds.

One new integration case reads the exact accepted original54/79f6/de60 chain to
verify compatibility with the new receipt wrapper, then proves a missing future
official receipt still refuses reference mode. It does not re-extract anything
or perform a genuine comparison. Synthetic fixture tests remain explicitly
synthetic. Temporary test files are exclusively created and cleaned inside
verified test roots; every test subprocess is bounded and joined.

Tests were repeated only after affected source or gate cases changed during
implementation. The previously accepted16POSIX tests and31Rust cases were not
rerun. No Rust compiler/cache slot, Java, VM, network, download, CI/provider job,
reference attempt, live-world/save/security or deployment operation was used.
Local C: had37.05GB free before work; only this small source package and bounded
synthetic temporary files were created. No quota scans, uploads or storage
cleanup were needed.

Tested local source-byte SHA256:

| File | SHA256 |
| --- | --- |
| `compare_numeric.py` | `7b219e384c94b5ca7afdb95b9f50284f4f4a830397dccb6fc6c867c0eac723de` |
| `test_compare_numeric.py` | `b5427572c16878451695805b52e9d3049e267490596a680db2a11e234c30dd14` |

Future ROOT invocation pins must reflect the actual selected source bytes;
another checkout's line endings are not assumed identical from commit identity
alone. Official Minecraft execution and actual numeric comparison remain held.
The genuine V19 origin diagnostic is unchanged, and full worldgen remains
unfinished. ROOT retains review, resource, publication, Railway and save custody.
