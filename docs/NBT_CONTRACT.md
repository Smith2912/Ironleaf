# Borrowed NBT structural contract

This originally authored parser traverses uncompressed NBT without producing an
AST, allocating heap memory, interpreting names, or normalizing numeric values.
It returns borrowed slices identifying one complete root. No decompression,
file I/O, region format, game registry or Java 26.3 packet schema is implemented.

## Historical evidence and intentional policies

The [historical wiki.vg NBT specification maintained by #mcdevs](https://c4k3.github.io/wiki.vg/NBT.html#Specification)
was consulted on 2026-10-11 for its prose and tag table. It describes tag IDs 0–12,
big-endian numeric widths, signed i32 collection counts, u16 byte-prefixed strings,
nameless list elements, and named compound children terminated by an unnamed End.
Named files start with a compound. This archived material is historical evidence,
not verification of Java 26.3; no linked implementation or artifact was accessed.

The parser's deliberate stricter policy rejects every negative array/list count.
The historical description allows nonpositive list counts and arbitrary element
types in that situation; this parser accepts only known types 0–12 even for empty
lists, and accepts End as list type only with zero count. Those stricter rules are
original policy and carry no acceptance-parity claim. Unnamed network roots are
an explicit caller mode, not established by this historical file specification.

## Public API and borrowing

`RootMode::NamedFile` requires root Compound (10) and reads its u16-prefixed name.
`RootMode::UnnamedNetwork` accepts root tags 1–12 without reading a name prefix.
End (0) is invalid at the root in both modes. Unknown root or compound-child tags
produce `UnknownTag`; unknown list element tags produce `InvalidListType`.

`parse_prefix(input, mode, limits)` accepts one root followed by trailing input.
`parse_exact` rejects trailing input with `TrailingData`. `parse_reader` clones
the existing borrowed Reader and assigns its advanced clone back only on complete
success; every error preserves the caller's reader position. Errors from Reader
operations are wrapped as `NbtError::Wire(WireError)`.

`ParsedRoot` contains the root's tag ID, optional raw root name, raw payload,
total consumed bytes and total tag count. Payload excludes root ID and root name
prefix/name. It includes a compound's final End marker. Slices retain the original
input lifetime and preserve byte values exactly. String values and names are raw
opaque byte sequences: there is no standard UTF-8 coercion, modified UTF-8
validation, replacement decoding or encoding-correctness claim. Compound child
order is retained in the raw payload; duplicate child names are accepted without
interpretation. Numeric payloads are traversed by width, not converted to values.

## Limits and accounting

`NbtLimits` supplies five independent usize bounds:

| Field | Accounting |
| --- | --- |
| maximum_bytes | Entire supplied input or all remaining Reader bytes, including trailing bytes |
| maximum_depth | Root depth is 1; each list element or compound child adds 1 |
| maximum_tags | Root, every list element and every compound child count; End terminators do not |
| maximum_collection_length | Per-array count, per-list count, and per-compound immediate non-End child count |
| maximum_string_bytes | Each root/child name or String payload's individual byte length |

Configured depth must be 1–64 inclusive; zero or a value over the hard cap returns
`InvalidLimits` even for empty input. All other zero limits are valid: zero byte
budget admits only empty input, which is structurally incomplete; zero tag budget
admits no root; zero collection limit admits empty collections; zero string limit
admits empty names/strings. The parser rejects excessive input before traversal.
The entire-remaining-input rule also applies to prefix parsing, so callers must
bound a transport slice explicitly rather than assume a prefix evades the cap.

Traversal uses bounded recursion with a hard maximum depth of 64 independent of
caller configuration. It checks depth and tag budget before child name/payload
traversal. List counts are checked against remaining tag budget before iteration;
nested elements consume further budget as visited. Array elements are not tags.
Array byte extents use checked count multiplication by widths 1, 4 or 8 and borrow
one bounded slice. Collection and string counts are checked before their contents
are consumed. There is no internal Vec, map, String, Box or other heap allocation.
Processing is bounded by supplied byte/tag/collection limits, with stack use
bounded by the hard depth cap. Checked arithmetic reports `SizeOverflow`.

Error precedence starts with invalid configured depth, then total input limit.
Root structure/type is checked before its name or payload. In lists the element
type is checked before count; known types with negative count return NegativeLength.
Truncation, missing compound End and incomplete fields return Wire(Incomplete).
No error returns a partial ParsedRoot and no parser operation accesses world or
simulation state. The parser cannot guarantee semantic validity of opaque text,
floating-point bits, duplicate names, or application schemas.

## Provenance and validation ownership

New source follows GPL-3.0-only. Only this branch's authored Reader implementation,
the owner's frozen M3 contract, and historical specification prose/table informed
this work. No Pumpkin source, decompiled implementation, JAR, extracted game data
or external NBT implementation was read or copied. Broader project prior reference
exposure remains acknowledged in PROVENANCE.md; no legal clean-room claim is made.
Lead owns Cargo, tests, integration and compilation. This team performed source
review only; no compile, runtime test, installation, server or client was executed.
