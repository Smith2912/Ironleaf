# Partial observation comparison

Original offline diagnostic tooling. Genuine vanilla observations and paired
chunk comparisons remain **zero** as of this milestone. Authored tests contain
synthetic values and hashes. This package does not execute Minecraft, authenticate
a reference run, decode release storage, or replace the complete-fixture comparator.

Run from this directory with the existing Python runtime:

```text
python -B -m unittest -v test_compare_observations
python -B compare_observations.py reference.json candidate.json domain.json report.json
```

Output creation is exclusive; an existing output is preserved. Refusal exits 2.
Exit 0 means a report was written, including different or inconclusive results;
it does not mean agreement. Read the verdict and coverage in the report.
Inputs and outputs are bounded to 16 MiB; a contract selects at most 131,072
samples. Details include the first 128 mismatches and unavailable samples; counts
and a canonical ordered mismatch digest cover every requested sample. JSON
duplicates, floats, nonfinite values and unknown fields are refused. The reused
original complete-fixture helper supplies tree bounds, canonical hashes and
duplicate-key rejection; its existing schema and tests are unchanged.
The helper is checked against a pinned source hash after CRLF to LF conversion;
only those checked bytes execute. Reports retain raw and LF helper hashes so the
same Git source works with either checkout newline convention.

## Interface and measurement boundary

`compare_observations(reference, candidate, domain_contract)` compares an explicit
sorted sample list. Freeze and retain the domain contract before inspecting the
candidate; the comparator records its canonical digest, but cannot authenticate
that historical ordering. Each sample uses absolute coordinates. Blocks use block
units; biomes use native quart units. A quart sample is never expanded into 64
independent block comparisons. Negative coordinates are retained exactly.

The `ironleaf-partial-domain-v1` contract contains `identity`, `samples`,
`phase_relation`, and `qualification_sha256`. Samples contain only `domain`
(`blocks` or `biomes`) and `coordinate` (three signed i32 integers). Identity pins
version 26.3, protocol 777, data version 5023, signed i64 `seed`, namespaced
`dimension` and `generator`, plus SHA-256 values `settings_sha256` and
`packs_sha256`. These are **effective** settings, not requested settings. Unknown
identity values may be retained as null in observations but prevent comparison.
A settings hash without a separately reviewed settings receipt proves no setting.

`ironleaf-partial-sample-observation-v1` contains `identity`, `provenance`, `phase`
and `samples`. Provenance contains `kind` (`synthetic`, `original-generation`, or
`saved-vanilla-observation`), `source_sha256`, and `receipt_sha256`. These are
caller claims, not authenticated evidence. Phases are `generation-snapshot` or
`post-stop-saved-state`. The domain contract explicitly selects
`generation-versus-saved` or `same-saved-phase`; mismatched phases are refused.

Observation samples contain domain, coordinate and status. Status `qualified`
requires `qualification_sha256` plus a value. A biome value is a namespaced
semantic identifier. A block value is `{name, properties}` with the **complete**
property map, including resolved defaults. The schema cannot establish property
completeness or confirm a packing contract; the qualification receipt must do so.
An explicit-overrides palette entry must not be promoted directly.

Other statuses are `missing`, `unknown`, `excluded`, `decode-failed` and
`unmeasured`; each requires a reason and forbids a value. Unlisted requested
coordinates are counted as `not-supplied`. Every requested coordinate appears in
the counts, including exclusions. Duplicate, unsorted and out-of-domain entries
are refused. Missing storage, sections or chunks never mean air, an empty
metadata domain, or a default biome.

## Reading results

The verdict is `inconclusive` when zero samples are comparable. Otherwise it is
`equal-at-measured-samples` or `different-at-measured-samples`; a measured equality
may still have incomplete requested coverage. Consult `counts`, per-domain counts,
side-specific status inventories, and `requested_domain_fully_measured` together.
Full parity, origin authentication and generation attribution remain false or
unqualified. No comparison counter is automatically promoted to genuine vanilla.

A future real comparison needs a separately reviewed sealed saved-world run
receipt, exact raw-source hashes, ordinary save/stop and writer-quiescence
evidence, settings/pack identity, and semantic qualification of the selected
domain. Compare actual measured saved values immediately once those prerequisites
exist; a generation snapshot versus later saved state is an explicit diagnostic.
Generation attribution needs a separate qualified writer/timing argument.

Existing outer `vanilla-reference/tools/section_view_storage_v2.py` retains typed
ByteArray/LongArray storage, caller packing contracts and unresolved semantics.
It is preserved. Its `indices` and explicit palette overrides alone do not supply
complete block states or release qualification. This package does not import it
or the private reference tree into the product/build graph. No foreign source,
datasets, runtime assets or registry tables were imported.

Noise, surfaces, caves, aquifers, structures, features and neighbor generation
ordering remain unmeasured. Requested/present/decoded chunk inventories stay in
the run receipt; sample availability alone cannot prove chunk completeness or
neighbor generation order.
