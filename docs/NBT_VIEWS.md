# Validated typed borrowed NBT views

`views::view_exact(input, RootMode, NbtLimits)` validates the entire root before
constructing a `RootView`. `view_reader` validates a prefix through a cloned
Reader and commits only after typed construction also succeeds. Both preserve
the structural parser's whole-input byte cap, root depth 1, configured depth
1–64, hard depth 64, total tag budget and per-collection/string bounds described
in [NBT_CONTRACT.md](NBT_CONTRACT.md). No unchecked public conversion from
`ParsedRoot` exists: its public, caller-forgeable fields are never trusted.

`RootView` exposes raw optional name, `value`, consumed bytes and tag count.
`ValueView` covers all tag payload types:

| Variant | Interpretation |
| --- | --- |
| Byte, Short, Int, Long | Signed i8/i16/i32/i64 values from big-endian bytes |
| FloatBits, DoubleBits | Original u32/u64 bit patterns; no float conversion or NaN normalization |
| ByteArray, String | Borrowed opaque byte slices |
| List, Compound | Borrowed validated lazy container views |
| IntArray, LongArray | Borrowed validated fixed-width integer array views |

Container/array wrapper fields are private and have no public constructors.
Wrappers are immutable and Copy; copying a view copies borrowed descriptors,
not payload bytes. There is no owned AST, Vec, map, String or heap allocation in
production view operations. Every slice points into the original caller input.
Raw names and String values receive no text decoding; modified UTF-8 helpers
are separate and cannot silently change raw-byte lookup semantics.

## Access and iteration

`IntArrayView` and `LongArrayView` provide `len`, `is_empty`, checked `get(index)`
returning Option<i32/i64>, and `iter`. Checked multiplication/addition and slice
access make huge or out-of-range indices return None. Iterators decode one value
at a time in physical order and return Result<i32/i64, NbtError> items.

`ListView` provides `len`, `is_empty`, `element_tag` and `iter`; `ListIter` items
are Result<ValueView, NbtError>. `CompoundView::entries` returns `CompoundIter`
items Result<NamedValue, NbtError>, with raw borrowed `name` and typed `value`.
Both container iterators lazily reuse the authored structural payload traversal
to identify one child boundary before constructing its typed value. Nested
views preserve absolute depth and original limits. The initial complete-root
validation establishes aggregate budgets; iteration never introduces new input.
Fresh per-subtree scans cannot weaken that initial validation. Work per scan is
bounded by the same byte/tag/depth policies; repeated caller-initiated scans may
repeat traversal work and are not globally metered across API calls.

All four iterator types implement FusedIterator: after exhaustion, or one
reported structural error, subsequent calls return None. Validated immutable
input means structural iterator errors are unreachable through normal public
construction; Result items retain explicit failure behavior for defensive use.
No sorting, deduplication, decoded-text lookup or mutation occurs.

`find_first(rawname)` returns the first physical exact-byte match, or None.
`find_unique(rawname)` scans all entries and returns None or the single match;
multiple exact-byte matches produce `LookupError::DuplicateName`. Parser errors
are wrapped as `LookupError::Nbt`. Duplicate compound names remain valid NBT and
remain visible through iteration. Different encodings are not equivalent names.

## Evidence and limitations

Eight authored test bodies cover signed scalar/array extrema, preserved NaN
payload bits, opaque borrowed bytes, array bounds and fused exhaustion, list and
compound order, duplicate lookup, explicit root modes, Reader rollback, forged
metadata, all five budget failures and nested containers. Tests are source-only;
this team performed no compilation or execution. Integration records evidence.
Snapshot serialization remains a separate original format; these views introduce
no Java 26.3 gameplay/schema, world persistence or encoding-validity claim.
The same [historical NBT specification](https://c4k3.github.io/wiki.vg/NBT.html#Specification)
and provenance recorded in NBT_CONTRACT.md apply; no new external implementation
or data was consulted. New source/documentation follows GPL-3.0-only.
