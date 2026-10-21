# Admitted snapshot export: original local producer

This isolated successor of `44b66ce157a58529b3df8fdd3d1ea78b70cecb08`
connects the qualified original `361e051a3e1d8149776323a57e6c950b9fe4093c`
draft/envelope to the existing ILCS encoder and numeric observation renderer.
The four draft/envelope source and test files are restored unchanged. No other
old projector, generator implementation or foreign dataset is imported.

## Actual path and limits of integration

`admit_chunk_output` produces the immutable complete input accepted by
`encode_admitted_snapshot_export`. The producer builds a canonical
`ChunkSnapshot`, calls the existing `snapshot::encode_snapshot`, and returns
three associated, immutable byte views:

1. The original ILCS bytes.
2. `ironleaf-candidate-snapshot-view-v1` JSON, retaining the existing schema.
3. A separate `ironleaf-admitted-snapshot-evidence-v1` JSON artifact.

The existing `export_snapshot_observation` example now calls the same public
`render_snapshot_view` implementation. It continues reading bare ILCS through
the existing decoder; bare ILCS carries no generation identity or biome data.
No generator, host route, saved world or capture process is invoked here.

The first dense block ID is the explicit sparse default; it need not mean air.
Every nondefault block is emitted in local x/y/z order. Draft storage is
x-fastest, then z, then Y, so the producer deliberately traverses it in a
different order. At most 98,303 nondefault entries and 983,054 ILCS bytes result.
Sparse defaults qualify only the declared `[-64,320)` range. Opaque IDs are
never inferred to be semantic block or biome identifiers.

## Separate evidence contract

Evidence is UTF-8 JSON followed by one newline. Integer fields remain exact
decimal integers, including signed 64-bit seeds and unsigned 64-bit revisions.
Binary fields use lowercase hexadecimal without prefixes. Strings use JSON
escaping, retaining Unicode heightmap names. The schema contains:

| Field | Exact meaning |
| --- | --- |
| `schema` | `ironleaf-admitted-snapshot-evidence-v1` |
| `projection` | `original-ilcs-block-projection-v1` |
| `identity` | All declared version, protocol, data version, seed, dimension, generator, minimum/maximum Y, settings/registry/data-pack digest words and exact `generation_flags_hex` bytes |
| `position`, `vertical` | The admitted chunk position and half-open block Y interval |
| `snapshot_hex` | Every returned ILCS byte, allowing an allocated downstream consumer to check byte equality without adding a Rust hash dependency |
| `biomes` | `layout: x-z-y-global-quart` and every one of 1,536 opaque IDs, x-fastest then z then global quart Y; quart X/Z width 4 and quart Y `[-16,80)` |
| `heightmaps` | Every admitted sorted name and its 256 absolute columns, x-fastest; range `[-64,320]` inclusive |
| `metadata` | All seven named domains: structure starts/references, feature results, block entities, block ticks, fluid ticks and lighting |
| `witness` | Center position, expanded identity, declared stage, revision, receipt digest and eight ordered dependency declarations with those same complete fields |
| `qualifications` | Explicit false qualification flags and downstream Python validation `not-attempted` |

Metadata `known-empty` and `opaque-bytes` are distinct states. The latter
includes the complete `payload_hex`; no semantic decoder is implied. Missing
or unknown domains cannot be exported from an admitted complete envelope.
The full immutable borrowed `EnvelopeInput` is retained as well; no domain is
replaced by its digest, byte count or a summary.

The neighbor declarations use the envelope's existing lexicographic offsets
`(-1,-1),(-1,0),(-1,1),(0,-1),(0,1),(1,-1),(1,0),(1,1)`.
Equality of supplied receipt words is not genuine neighbor closure. The
declared full-frozen-before-ticks stage is not independent zero-tick evidence.

## Bounded transactional behavior

`ExportLimits` bounds ILCS entries/bytes, view bytes, evidence bytes, their
combined returned bytes and simultaneous logical staging bytes. Planning uses
checked arithmetic and the same counting/rendering routines. The producer
checks all logical limits and available work before any output allocation.
Reservations are fallible. Input and caller work remain unchanged on refusal;
caller work is debited only after all three outputs are complete.

Let `R` be the sum of the three returned byte lengths, `E` the nondefault entry
count, and `H` the admitted heightmap count. The explicit original accounting is:

```text
staging = E * size_of::<(LocalBlockPos, BlockState)>() + R
work = 4 * 98,304 + 2 * 1,536 + 2 * H * 256 + 2 * R
```

These are logical storage/work policies, excluding allocator overhead and
already-owned caller input. They are not native operation or heap measurements.
No file is written by this library API. Exclusive creation and regular-path
checks in the existing example remain in place.

## Downstream allocation still required

The frozen `51799c96e83f9d36e1adf3b1ccbadd0a6e046d61` Python readiness path is
unchanged. Its existing exporter reads `exporter_receipt` opaquely and caps it
at 262,144 bytes. Complete evidence can exceed that limit; it must remain a
separate artifact. The legacy path still reports full admission not attempted
and biome samples unmeasured. This producer does not authenticate or repair
that missing downstream boundary.

The next local owner must allocate a bounded consumer that independently pins
the three artifacts, checks `snapshot_hex` equality, validates the numeric view
against the existing decoder, compares the full expected identity/stage and
neighbor declarations, and retains explicit qualification limits. It must
explicitly project `data_packs_sha256` to partial-schema `packs_sha256`; the
partial schema has no registry/flag fields. It must keep receipt digest words
distinct from complete-fixture semantic neighbor digests. Opaque biome IDs and
metadata require separately qualified semantic normalization. No field may be
invented to satisfy the complete fixture schema.

## Verification and reference boundary

Checks are pending the owner's compiler allocation. Tests are synthetic
structural regressions, including actual admission, the existing encoder and
decoder, shared example rendering, negative coordinates and all-domain evidence
retention. Compilation or synthetic equality cannot establish vanilla parity.
Genuine fixture pairs: **0**. Native generation mismatches: **unknown**.

Before implementation the retained reference index/manifest and relevant
`SerializableChunkData.java` field declarations were reviewed read-only in the
approved local environment. The retained file was 31,679 bytes, SHA-256
`dc0e0248d6521915cd88355f167b8eed2b19d16e33c210e6505adfa687ec1beb`.
No source, JAR, asset, registry dataset or implementation was copied into the
product; no reference execution or new capture was attempted. Existing original
Ironleaf draft, envelope, ILCS codec and observation interfaces govern this seam.
