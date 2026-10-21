# Candidate output readiness

This original offline wrapper connects the existing candidate snapshot exporter
to the existing partial observation comparator. It reports the stage that ran or
refused, exact input/source identities, and the existing tools' coverage results.
It creates no world or reference fixture and executes no Rust binary, server,
capture, network request, or child process.

The isolated package starts at `045c0eea0a478d91e046422d2fb772274ce9bc32` on
`codex/candidate-output-readiness-20261021`. It owns only `preflight.py`,
`test_preflight.py`, and this README. Existing code and release branches remain
unchanged. Python checks require a frozen source pin and retained bounded
process/exit/preservation receipts; their results are separate from this source.

## Invocation and control

```text
python -B preflight.py CONTROL.json BUNDLE_ROOT NEW_REPORT.json
```

The control is exactly:

```json
{
  "schema": "ironleaf-candidate-output-readiness-control-v1",
  "export_manifest": {"path": "candidate/export.json", "bytes": 123, "sha256": "..."},
  "reference": null
}
```

The illustrative artifact size/hash above must be replaced with actual frozen
values. `export_manifest` is an existing
`ironleaf-candidate-observation-export-v1` manifest. An optional `reference`
artifact has the same `{path, bytes, sha256}` shape and contains an existing
`ironleaf-partial-sample-observation-v1` reference observation. All artifact paths
are relative to `BUNDLE_ROOT`; absolute, noncanonical, linked, conflicting,
size-mismatched, or hash-mismatched inputs refuse under the existing custody
rules. A supplied reference still requires external origin/qualification review.

The in-memory entry point is `preflight(control, bundle_root)`. It returns a
report without writing any files. Neither entry point decodes ILCS itself or
recomputes semantic mappings, sample counts, terrain, or neighbor algorithms.

## Source and stage binding

Five existing original helper sources are checked by exact LF-normalized SHA256
before the exporter chain executes. Their actual raw hashes and byte counts are
also reported, so CRLF checkouts remain distinguishable. This reuses the existing
exporter, partial comparator, matrix custody helper, and complete validator.
`worldgen-reference/admit_bundle.py` is pinned as the existing complete-neighbor
admission authority, but is **not called** by this partial-input route.
The wrapper records its own bounded raw source hash on reports when available,
including early refusals. Missing own-source evidence refuses successful work at
the helper-identity stage before any candidate artifacts are read.

The fixed stages are helper identity, control manifest, export manifest, input
budget, candidate export, domain contract, reference observation, and partial
comparison. An upstream refusal records its active stage and a reason bounded to
512 characters. Later stages remain `not-run`; comparison counts and measured
mismatches remain unavailable. Previously completed export evidence is retained
when a later stage refuses. File-reading failures do not become terrain mismatches.

Candidate export and comparison use the existing functions directly. The
candidate receipt and successful comparison object are retained without changing
their count/status/qualification fields. Input records merge by exact path and
declaration; a cross-stage declaration conflict refuses. The wrapper does not
authenticate the claimed receipts or their relationship to source execution.

With `reference: null`, export can complete, but the reference and comparison
stages remain `not-run`, `comparison` is null, and
`measured_sample_mismatches` is null. With a supplied reference, the existing
comparator checks exact effective identity, phase relation, and requested sample
membership. A successful comparison retains its measured-sample verdict and
counts; even zero measured mismatches establishes no full-generation parity.

The CLI returns 0 after writing a successful export-only or compared report.
This describes tool completion, including comparisons that find differences.
It returns 2 for refusal. A valid new destination can receive a structured
control/input refusal report. If helper identity or output custody is unavailable,
the CLI refuses on stderr without replacing an existing destination. All report
creation is exclusive. An I/O failure can leave a new incomplete report, which
must not be accepted as a successful execution.

## Finite bounds

Control/helper source files are at most 256 KiB and individual artifacts at most
16 MiB; the existing exporter keeps its stricter per-domain bounds. Before the
exporter reads its inputs, a combined read reservation charges all declared
upstream reads, the wrapper's actual manifest read and future domain/reference
reads, plus a conservative 256 KiB control allowance, against the existing
128 MiB total limit. Repeated reads are charged independently. A successful
report records the exact charged total; unavailable failed-stage consumption is
not invented. Original JSON/tree/sample/inventory bounds are retained.

Reports are bounded to 4 MiB using incremental encoding. If the composed result
exceeds that cap, the wrapper emits an explicit `report_encoding` refusal with
large result objects removed and comparison/mismatch fields unavailable. The
earlier stage statuses remain visible. Control read hashes identify only the
actual bytes read; an oversized prefix is marked incomplete.

Checks are original synthetic tests only, using owned temporary roots. No cache,
fixture dataset, dependency install, hosted run, or native execution is needed.

## Full output and neighbor boundary

The registered Rust envelope retained from
`361e051a3e1d8149776323a57e6c950b9fe4093c` has no production serialization caller
in the starting composition. Its borrowed complete draft, typed heightmaps,
seven metadata domains, and external stage/dependency declarations cannot be
constructed from the sparse ILCS observation route. Biome samples remain
`unmeasured`; full native block/biome coverage, heightmaps, generation metadata,
and stage/dependency evidence are unavailable from this route. The report always
marks Rust envelope admission and complete-neighbor bundle admission
`not-attempted`.

Existing `admit_bundle.py` already validates full 3×3 export closure and recomputes
primary-to-neighbor semantic links from complete exported fixtures. Existing
`run_matrix.py` compares complete block, biome, heightmap, metadata, and neighbor
domains. This wrapper neither replaces those gates nor infers complete neighbor
admission from a partial snapshot inventory. Pack digests, registry identity,
structured generation flags, opaque metadata bytes, receipt digests and semantic
neighbor digests remain distinct representations requiring a real qualified
adapter. A partial identity or a receipt-looking word cannot bridge them.

At the last locally verified checkpoint, genuine fixtures and paired chunk
comparisons were both zero, and generation mismatches were unknown. Synthetic
inputs, passing tests, a report, or equal measured samples do not change that
status. Actual envelope/output activation and genuine vanilla fixture comparison
remain later owner-assigned milestones.


## Linked candidate inputs

The reused exporter now accepts an explicit v2 candidate manifest. Its separate
full admitted evidence and small admission-requirements artifacts are charged in
`input_budget` before export. A malformed or inconsistent link refuses in
`candidate_export` before reference comparison; no mismatch count is invented.
The exporter and new validator are both source-pinned with the existing comparator
helpers. V1 inputs retain their original behavior.

A successful structural v2 link is visible inside `candidate_export_receipt`.
This wrapper still cannot authenticate Rust execution or admit actual singleton
neighbor fixtures: `rust_envelope_admitted`, complete-neighbor, genuine vanilla
and parity flags remain false/not-attempted. Retained opaque biome words and
metadata are not promoted to semantic sample observations. Existing16MiB artifact,
128MiB total-read and4MiB report bounds remain unchanged.
