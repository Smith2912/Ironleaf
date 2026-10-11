# Original internal chunk snapshot v1

This format is originally authored for Ironleaf. It is not NBT, Anvil, a region
file, a Minecraft packet, or evidence of compatibility with any game release.
Encoding and decoding operate on caller-owned memory only; no file I/O occurs.

All multi-byte integers use big-endian representation. Signed integers retain
their two's-complement bit patterns. The exact header is 24 bytes:

| Offset | Length | Field |
| --- | --- | --- |
| 0 | 4 | Magic ASCII `ILCS` |
| 4 | 2 | Version u16, exactly 1 |
| 6 | 2 | Reserved flags u16, exactly 0 |
| 8 | 4 | Chunk x, signed i32 |
| 12 | 4 | Chunk z, signed i32 |
| 16 | 4 | Default opaque internal state, u32 |
| 20 | 4 | Entry count, u32 |

Each entry is exactly 10 bytes:

| Offset within entry | Length | Field |
| --- | --- | --- |
| 0 | 1 | Local x, u8 |
| 1 | 4 | World y, signed i32 |
| 5 | 1 | Local z, u8 |
| 6 | 4 | Opaque internal state, u32 |

Local x and z must be below 16. Entries must be strictly ascending by the tuple
`(x, y, z)`, using signed y ordering; duplicates and descending positions are
rejected. State values equal to the snapshot default are rejected as redundant.
The encoder validates input order and never sorts. Chunk coordinate and opaque
state domains retain their complete i32 and u32 ranges. Zero entries are valid.

There is exactly one snapshot per supplied buffer. Its byte length must equal
`24 + count * 10`; short headers, incomplete entries and trailing bytes are
errors. Unknown magic, version and nonzero flags are errors. Callers supply
`SnapshotLimits { maximum_bytes, maximum_entries }` for both operations.
Checked size arithmetic and count/byte limits precede allocation. Encoder entry
validation also precedes allocation. Decoder validates the header and exact
length before fallibly reserving its bounded entry vector, then validates every
entry while staging. Allocation reservation failures return `AllocationCapacity`.
No partial snapshot is returned on any error and neither codec accesses a store.

`ChunkStore::restore_chunk` separately checks its own logical capacities and
configured default identity before atomically replacing a chunk. Decoding is
not authorization to restore, and codec limits do not replace store limits.
Restoration's BTreeMap allocator behavior remains documented in team-world.md.

Error precedence is deterministic: decoder input byte limit, short header,
magic/version/flags, count and computed byte limits, exact length, allocation,
then entry validation. Encoder count/computed byte limits and u32 count range
precede entry validation and allocation. Entry checks run coordinates, redundant
default, then order; adjacent duplicates have a distinct `DuplicateEntry` error.
A nonadjacent duplicate necessarily violates ascending order before it can be
accepted and may therefore produce `NonCanonicalOrder` instead.

This format and its test vectors were authored from the owner's frozen M2
contract; no external implementation or persisted game data was consulted.
The project acknowledges earlier reference exposure in PROVENANCE.md and makes
no legal clean-room claim. Newly authored content follows GPL-3.0-only.
