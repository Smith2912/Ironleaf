# Original offline typed NBT capture groundwork

**Implemented and synthetically tested:** bounded lossless typed NBT decoding,
explicit raw/gzip/zlib decompression, immutable byte provenance and an offline
capture/verification CLI. **Not implemented:** region framing, saved chunk/section
schema, block/biome palette extraction, complete reference exporter, actual
vanilla capture or generation parity. No adapter placeholder claims those stages
complete. No game, JAR, extracted resource, source implementation or registry
dataset was inspected, imported or executed in this package.

## Facts used and remaining schema boundary

The retained original [NBT structural contract](../../docs/NBT_CONTRACT.md) and
[typed views](../../docs/NBT_VIEWS.md) document the previously consulted
[historical #mcdevs NBT format description](https://c4k3.github.io/wiki.vg/NBT.html#Specification):
tags 0–12, signed big-endian integers, float/double widths, signed i32 collection
lengths, u16 byte lengths for strings/names, named Compound file root, unnamed
list elements and unnamed End terminators. The retained
[text evidence](../../docs/M4_PROTOCOL_RESEARCH.md) explicitly distinguishes raw
bytes from decoded text and preserves isolated UTF-16 units. This new package
uses those finite facts and the original repo's policies, without rereading an
external implementation. These historical generic facts do not establish 26.3
saved-chunk fields or string-encoding selection.

The parent separately consulted the primary
[Minecraft 1.20.5 release notes](https://www.minecraft.net/en-us/article/minecraft-java-edition-1-20-5),
which identify region-file-compression choices deflate (default) and lz4. That
fact supplies **neither region framing nor a 26.3 codec/schema pin**. The generic
CLI's explicit gzip/zlib modes are tested compression wrappers, not claims that
an arbitrary region payload uses either. LZ4 is deliberately unsupported here.

Before implementing an actual saved-region adapter, obtain reviewed finite
facts for location/timestamp table framing, entry widths/order, sector allocation
rules, framed lengths, compression identifiers, external-chunk handling and the
exact target release's supported forms. Before a section extractor, establish
saved chunk/section field names and types, coordinate/section-Y semantics,
palette entry/property schema, long-word packing and padding, index order,
singleton/missing-section meaning, biome resolution and the complete vertical
domain. Existing **wire** palette facts cannot substitute for **disk** evidence.
These gaps were reported before choosing any layout; no such layout is guessed.

## APIs and exact preservation

`bounded_nbt.py` exports:

- `decode_nbt(raw: bytes, limits=NbtLimits()) -> NamedTag`: one exact named
  Compound file root. It accepts immutable bytes only and refuses trailing input.
- `Tag(tag, value)`, `NamedTag(name, value)`, `ListPayload(element_tag, items)`:
  immutable decoder nodes, with physical Compound child order and duplicates
  retained. End terminators are represented structurally rather than as children.
- `unique_field(compound, raw_name, expected_tag=None)`: explicit semantic lookup
  refuses missing, duplicate or mistyped raw names; it never chooses last-wins.
- `array_values(tag)`: signed ByteArray/IntArray/LongArray iterator, preserving
  raw original array bytes in the node; no large integer-list allocation.
- `typed_json(root)`: JSON-ready `ironleaf-lossless-nbt-v1`. Every numeric tag
  width remains explicit; float/double values use original fixed-width `bits_hex`;
  strings/arrays use `bytes_hex`; raw names use `name_hex`; Lists retain their
  element tag; Compounds remain ordered entry arrays, including duplicates and
  unknown fields. No Unicode replacement, NaN canonicalization, sorting of
  physical fields, registry lookup or unrecognized-field omission occurs.

`typed_json` is intended for decoder-produced nodes; it is not an independent
validator of caller-forged Python objects. Float bit values never become JSON
floating numbers. Negative signed array values have exact stored two's-complement
bytes and retain their array element width.

`capture_nbt.py` adds:

- `decompress_nbt(raw, mode, limits=CaptureLimits()) -> bytes`: mode must be
  `raw`, `gzip` or `zlib`; there is no magic-byte guessing. Compressed modes require
  one complete checksum-valid stream, EOF and no unused/unconsumed input. Trailing
  bytes, concatenated members (even an empty second member), truncated streams,
  dictionary-dependent streams and output-cap overruns refuse. Decompression
  uses an explicit maximum output plus one sentinel byte, without unbounded flush.
- `capture_bytes(raw, mode, source_path, limits) -> dict`: creates
  `ironleaf-offline-nbt-capture-v1`, retaining raw and decompressed sizes/SHA-256,
  explicit mode/limits, all typed NBT and explicit unqualified flags. The source
  path is an externally supplied identity label; the CLI records its resolved
  absolute regular-file path. A hash/path is not independent provenance authority.
- `encode_capture`: measures JSON incrementally with a hard byte cap before any
  output file is created. `write_exclusive` uses `xb`, never overwrites, and leaves
  any partial file on I/O failure for inspection rather than retrying/replacing it.
- `verify_capture(capture, raw, mode, source_path, limits)`: recomputes the complete
  typed capture from the caller-pinned bytes/mode/path/limits. Canonical JSON
  equality is type-sensitive, including Boolean/integer differences. A matching
  self-reported digest alone is insufficient. Extra/missing fields also fail.

## Bounds and operational limits

| Resource | Default and hard ceiling |
| --- | ---: |
| Raw/compressed input | 8 MiB |
| Decompressed NBT | 8 MiB |
| Nested NBT depth | 64; root depth 1 |
| Total non-End NBT tags | 65,536 |
| Elements per array/list or immediate Compound children | 262,144 |
| Bytes per name/string | 65,535 |
| Capture JSON output/input | 16 MiB |

Each bound may be lowered by the programmatic limits, never raised above these
ceilings. Counts/depth/tag budgets are checked before child allocation or array
extent traversal. Known empty End lists are accepted; negative counts and unknown
list types refuse even when empty, matching the original parser's stricter policy.
No universal NBT acceptance or exact allocator-memory guarantee is claimed.
One bounded regular-file read prevents post-stat growth bypassing the byte cap.
Filesystem input paths/ancestors must remain trusted and stable; this is not a
race-proof file sandbox. File I/O is synchronous; an external watchdog is needed
for a hard wall-clock or process-memory ceiling. Compression and parsing work is
bounded by admitted bytes/output/tags/depth; no network or background job is used.

## CLI use with future independently produced files

```text
python -B scratch/worldgen-reference/capture_nbt.py capture INPUT.nbt CAPTURE.json --mode raw
python -B scratch/worldgen-reference/capture_nbt.py verify INPUT.nbt CAPTURE.json --mode raw
```

Use `--mode gzip` or `--mode zlib` only when the independently reviewed input
contract identifies that wrapper. The tool never treats `.mca` as an NBT document.
Input and verification capture paths must resolve to regular files. Capture output
is exclusive-create; missing output parents are not created. Exit 0 means the
requested bounded capture/verification completed; exit 2 is refusal. A partial
output after I/O failure is not a successful capture and must not be admitted.

The tool does not mutate inputs, auto-create a world, invoke an exporter/game,
download content or generate reference goldens. CLI commands above are future
usage examples, not evidence that any actual reference file was processed.

## Synthetic validation and comparison compatibility

Run the ten new test methods using:

```text
python -B -m unittest discover -s scratch/worldgen-reference -p test_bounded_nbt.py -v
python -B -m unittest discover -s scratch/worldgen-reference -p test_capture_nbt.py -v
```

They cover every numeric type and signed boundary; preserved NaN payload/-zero
bits; invalid text bytes; arrays and nested/duplicate/unknown fields; every prefix
truncation of a nested NBT document and both compressed streams; trailing input;
negative/huge collections; configured caps/depth; compression bombs and checksums;
concatenation; wrong-mode refusal; exact output-byte caps; and tampered provenance,
scalar types, names, unknown-field omission, source identity and qualification flags.
File API contract tests use in-memory mocks and require exclusive `xb`; tests create
no temporary files, game data or outputs outside the new authored scratch files.

The existing comparator accepts `ironleaf-original-fixture-v1`, not this capture
schema. It expects complete block/air/fluid and quarter-resolution biome coverage,
canonical state/property/biome registry identities, exact settings/seed/dimension,
heightmaps, seven metadata domains and verified neighbor links. This raw typed
capture must **not** be renamed or auto-promoted into that fixture. Its preserved
NBT can also exceed the comparator's depth-20 schema after typed wrappers; a
future normalization review must account for that without truncation or omission.

In particular, files alone do not verify seed/settings/pack origin, reference
artifact identity, a generation-before-game-ticks boundary or request/internal
generation order. They may not retain a complete feature-placement trace needed
by `feature_results`. Raw preserved unknown fields cannot establish that domain's
completeness. Region-slot overlap, external chunk data, palette validity, negative
coordinate mapping, full height coverage and ancillary semantic normalization
remain **unimplemented**, awaiting the finite disk-format contract and independent
review. No silent empty metadata or narrowed-domain pass is produced here.
