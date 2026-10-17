# Original Ironleaf chunk NBT record v1

This small paired reader/writer stores a ChunkSnapshot in an originally authored
NBT schema. It is not a generic AST writer, vanilla chunk layout, Anvil/region
format, disk service, compression format or game-registry mapping. Only memory
slices are accepted and returned; no world/store mutation or file I/O occurs.
Historical NBT tag evidence and strict structural parser policies remain those
documented in [NBT_CONTRACT.md](NBT_CONTRACT.md).

## Frozen API and schema

`RecordLimits { maximum_bytes, maximum_entries }` supplies independent usize caps.
`write_chunk_record(&ChunkSnapshot, RootMode, RecordLimits, &mut [u8])` returns
the written length. `read_chunk_record(&[u8], RootMode, RecordLimits)` returns a
validated owned sparse snapshot whose allocation is bounded by its entry count.

Root is Compound. NamedFile requires the exact 13 ASCII bytes `IronleafChunk`;
UnnamedNetwork has no root name prefix. The root has exactly these five fields:

| Raw ASCII name | NBT payload type | Constraint |
| --- | --- | --- |
| schemaVersion | Int | Exactly 1 |
| chunkX | Int | Full signed i32 |
| chunkZ | Int | Full signed i32 |
| defaultState | Long | 0 through u32::MAX, opaque internal identity |
| entries | List of Compound | Element type must be Compound even when empty |

Every nameless list element contains exactly four named fields:

| Raw ASCII name | NBT payload type | Constraint |
| --- | --- | --- |
| localX | Byte | Signed value 0 through 15 |
| y | Int | Full signed i32 |
| localZ | Byte | Signed value 0 through 15 |
| state | Long | 0 through u32::MAX, opaque internal identity |

Writer emits fields in listed order. Reader accepts arbitrary field order but
requires exact raw names, unique fields, correct types and no missing or unknown
fields. Entries must be strictly ascending by signed tuple `(x, y, z)`, unique,
and non-default. Writer rejects noncanonical input rather than sorting; reader
preserves list order. Equal state values do not make duplicate positions valid.
State Long values avoid loss of the full internal u32 range. Negative or excessive
Long values are rejected; Byte values are interpreted as signed before range checks.
No text decoding, decoded-name equality, name deduplication or guessed vanilla ID
is involved. Encoded buffers must contain exactly one record with no trailing bytes.

## Size, bounds and atomic output

Independently recomputed fixed layout:

| Component | Bytes |
| --- | ---: |
| Root Compound ID | 1 |
| schemaVersion Int field | 20 |
| chunkX and chunkZ Int fields | 13 each |
| defaultState Long field | 23 |
| entries List header including element type/count | 15 |
| Root End | 1 |
| Optional root u16-name prefix plus 13 bytes | 15 |
| Entry localX Byte / y Int / localZ Byte / state Long / End | 10 / 8 / 10 / 16 / 1 |

Total is `86 + 45 * count` for unnamed roots and `101 + 45 * count` for named
roots. Count must fit signed i32. Checked multiplication/addition, entry/byte caps,
all canonical/local/default checks and caller-buffer capacity precede the first
write. Every returned writer error preserves the entire caller buffer. Once
writing starts, only premeasured fixed ASCII names and fixed-width scalar writes
remain, with no allocation or fallible operations. Bytes beyond returned length
are preserved. Buffer capacity includes only the intended prefix, not an unchecked
unbounded grow operation.

Reader first performs complete typed borrowed NBT validation, with derived caps:
depth 4, tags `6 + 5 * maximum_entries` computed with checked arithmetic,
collection length `max(maximum_entries, 5)` and individual string/name bytes 13.
The record byte cap covers the entire supplied input. Six base tags are the root
and its five children; every entry adds its Compound and four children. Depth 4
is root -> entries List -> element Compound -> scalar field. Internal schema
inspection uses scalar Options/bit flags, with no map allocation. Entry count is
checked independently before fallible Vec reservation; each entry is then fully
validated before insertion into the staged output. No partial snapshot is returned.

Malformed input may fail a derived structural bound before reaching a specific
schema error. For example a sixth root child can exceed the structural collection
cap at low entry limits, and a long unknown name can exceed the name-byte cap.
Both are deliberate bounded rejection. Oversized configured maximum_entries can
overflow derived tag arithmetic and returns SizeOverflow even for empty input.
All negative list lengths are rejected by the strict NBT parser. Allocation failure
returns AllocationCapacity. World restoration remains a separate atomic operation
with independently checked default identity and store capacities.

## Evidence, provenance and limits

Eleven authored test bodies cover both modes and exact sizes, opaque full-range
states/coordinates, direct typed-view inspection, empty records, every truncated
prefix, trailing bytes, schema/root identity, arbitrary field order, duplicate,
missing, unknown and mistyped fields, invalid local/state ranges, negative counts,
wrong empty-list type, independent caps, canonical entry order and buffer rollback.
They are source-only; this team performed no compile or execution. Lead records
compile evidence and integration review separately.

Only the owner's original schema contract and existing authored NBT/view/model
contracts informed this implementation. No external implementation, game artifact,
registry data or asset was imported. No new specification establishes this custom
schema. Broader prior reference exposure remains documented in PROVENANCE.md;
there is no legal clean-room claim. Newly authored code/docs follow GPL-3.0-only.
