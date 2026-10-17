# Canonical modified UTF-8 writer

This original writer accepts raw UTF-16 code units and writes into caller-owned
buffers. It performs no heap allocation, scalar coercion, surrogate repair,
normalization, String creation or file/transport operation.

The [Java 25 DataOutput.writeUTF prose](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataOutput.html#writeUTF(java.lang.String))
was read on 2026-10-11. Its format description gives canonical one-/two-/three-byte
encoding and a u16 byte-count prefix capped at 65535. Displayed encoding
expressions were visible but were not copied or mechanically translated; no JDK
implementation was read. This writer uses originally authored base-64 digit
division/remainder. Earlier DataInput exposure remains recorded in
[MODIFIED_UTF8.md](MODIFIED_UTF8.md).

## API and mutation contract

`text_write::encoded_length(units, Mutf8Limits)` computes body bytes with checked
usize arithmetic after checking the unit policy. Canonical widths are two for
zero, one for 1-127, two for 128-2047 and three for every other u16 value, including
all surrogate code units. Body byte policy is checked as the sum grows.

`encode_mutf8(units, limits, output)` performs that preflight and checks output
capacity before writing. `encode_prefixed_mutf8` additionally requires a body
representable by u16, computes prefix-plus-body length with checked addition and
checks output capacity before writing either prefix or body. Prefix bytes do not
count against the caller's body-byte limit. Return values count bytes written,
including prefix bytes when present. Every returned error leaves the entire
output unchanged. Success preserves unused tail bytes. Input units are immutable.

Errors are `UnitLimit`, `ByteLimit`, `SizeOverflow`, `OutputCapacity` with required
and available counts, and `PrefixLength`. Unit policy precedes byte traversal;
body byte/size checks precede prefix representation, which precedes total/output
checks. Emission is an infallible private pass over already checked lengths.
No allocation error exists because production functions allocate no heap memory.
Computing a length and emitting it require bounded linear scans of caller input.

## Unit preservation and evidence

Canonical output validates under the paired canonical reader and preserves its
u16 sequence, including supplementary surrogate pairs and unpaired surrogates.
This is unit preservation, not a promise that every input sequence forms valid
Unicode scalars. Decode-and-encode of compatible literal-NUL or overlong bytes
produces canonical bytes; it does not preserve those original byte spellings.

Seven independently authored test bodies describe canonical boundary byte
vectors, mixed units and scalar errors, exact/short outputs and unchanged errors,
byte/unit policy atomicity, paired prefixed reading, body lengths 65535/65536,
empty output and compatible-input canonicalization. Large fixture allocations
occur only in test source. Tests were not executed; lead owns compile evidence.
Practical slices cannot exercise a usize sum overflow on this host with small
fixtures; overflow handling was reviewed in source and remains unexecuted.

There is no tested Java runtime acceptance or Minecraft release/schema claim.
No external codec, game asset, extracted data or decompiled implementation was
used. Source and fixtures follow GPL-3.0-only; prior project exposure remains
acknowledged in PROVENANCE.md without a legal clean-room claim.
