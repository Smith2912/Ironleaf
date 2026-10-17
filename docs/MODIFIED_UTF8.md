# Borrowed modified UTF-8 view

This is an original allocation-free validator and iterator. It does not create
a Rust String, replace invalid scalars, normalize text or claim game-release
compatibility. It is optional: structural NBT parsing still preserves raw bytes.

## Evidence and modes

The [Java 25 DataInput modified UTF-8 description](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#modified-utf-8)
and [readUTF group-acceptance prose](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#readUTF())
were read on 2026-10-11. They specify one-, two- and three-byte groups, encoded
NUL and supplementary characters represented by surrogate pairs. The readUTF
description permits literal NUL and non-shortest two-/three-byte groups through
its group rules. No JDK source, external implementation or Java runtime was read
or run. The page displayed decoding expressions; that exposure is acknowledged,
but expressions were not copied or mechanically translated. This implementation
accumulates six-bit digits in an originally authored traversal.

`Canonical` is explicit policy: ASCII units 1-127 use one byte; zero uses C0 80;
units 128-2047 use two bytes; units 2048-65535 use three bytes. Surrogate code
units are accepted. Literal zero, overlong forms, bad continuations, stray
continuation leads, four-byte groups and truncated groups are rejected.
`DataInputCompatible` models only the documented group acceptance: one byte
including zero, two-byte groups and three-byte groups, with valid continuations
but no shortest-form requirement. It is not tested Java runtime acceptance and
does not establish 26.3 compatibility.

## API and limits

`validate_mutf8(input, Mutf8Limits, ValidationMode)` validates a complete borrowed
slice. Limits independently cap bytes and UTF-16 units. Byte policy is checked
before traversal; unit policy is checked before each group. Zero limits accept
empty input. No heap allocation occurs. Errors identify input limits, unit-limit
offsets, invalid leads/continuations, truncated group start and expected width,
or noncanonical group start. Width availability precedes continuation checks;
canonical range checks come last. Offsets are body-relative byte offsets.

The private immutable `Mutf8View` exposes `bytes`, `len_units`, `is_empty`,
`units`, `scalars` and `eq_units`. Unit iteration returns the original u16
values, including unpaired surrogates, with an exact remaining-unit count.
Scalar iteration uses Rust `decode_utf16`: pairs yield one char; unpaired
surrogates yield `DecodeUtf16Error`. No replacement character is inserted.
Equality compares decoded units, so compatible overlong and canonical forms
can be equal despite different bytes. Its work is bounded by validated units.

`read_prefixed_mutf8(&mut Reader, limits, mode)` consumes one u16-byte-prefixed
field. It clones the Reader, checks declared byte policy before taking the body,
validates it, and commits only on success. Transport truncation is `Wire` error;
every error preserves the original cursor. The byte cap applies to the declared
field body, not trailing transport bytes. Callers bound outer frames separately.

Eight synthetic test bodies describe numeric boundaries, canonical/compatible
differences, surrogate pairs/errors, malformed groups and offsets, budgets,
borrowed identity, unit equality, and prefixed-field success/rollback. These
sources are compile-only and have not executed. Lead owns compile evidence.
No allocator-fault test is needed for code with no heap allocation.

New source, fixtures and documentation follow GPL-3.0-only. Prior project
reference exposure remains recorded in PROVENANCE.md; no legal clean-room claim
is made. No game assets, extracted text or decompiled implementations were used.
