# Protocol team delivery

This bounded milestone adds `primitive::StringLimits` and
`Reader::string_utf8`, returning a string borrowed directly from the input.
Callers independently choose maximum UTF-8 bytes and maximum UTF-16 code units.
The signed VarInt declares byte length. Negative length, malformed VarInt,
excess bytes, incomplete body, invalid UTF-8 and excess UTF-16 units are rejected;
every failure preserves the reader position, including the entire prefix.
The implementation allocates nothing and scans only the bounded field. A
supplementary scalar consumes two UTF-16 units; BMP scalars consume one. Checked
subtraction avoids cap arithmetic overflow. There are no default caps or assumed
relationships between the two caller caps.

`Reader::i32_be` adds transactional signed big-endian reads for integration's
original internal envelope. It does not assign meaning to coordinates or state
fields and does not introduce vanilla registry IDs.

## Source review and policy limits

- Existing `decode_varint` caps input at five bytes, rejects overflow bits and
  accepts nonminimal encodings. Strings retain those policies. Strict overflow
  rejection and nonminimal acceptance are unverified against Java 26.3.
- Existing fixed-width reads and `take` commit only on success. The new method
  uses a candidate reader and commits only after validation of the whole field.
- Existing uncompressed frame parsing bounds the prefix and body, borrows the
  payload and returns incomplete transport input without allocation. A complete
  frame with a truncated packet ID is rejected. The encoder checks lengths and
  uses fallible reservation. Callers still must cap transport buffers before
  invoking the parser; no transport is implemented here.
- A zero frame-prefix cap deterministically rejects any input with
  `LimitExceeded`; no implicit fallback exists. Caller-selected prefix caps are
  application policy, not documented release maxima.
- Strings reject malformed UTF-8 rather than replacing it, accept embedded NUL,
  and perform no normalization or semantic validation. UTF-16 code units are
  deliberately distinct from scalar counts and grapheme counts. This is original
  policy required by [Shared contract v0.1](TEAM_CONTRACTS.md), whose protocol
  assignment explicitly requires UTF-16-measured UTF-8 primitives; it is not a
  release compatibility assertion.
- No protocol IDs, packet schema, compression, encryption, sockets, handshake or
  version transitions were added. `profile::resolve(Java26_3)` still returns
  `EvidenceRequired`. There is no supported Minecraft release.

## Evidence and provenance

Reviewed only this crate's original source, its manifest, `AGENTS.md`,
`docs/TEAM_CONTRACTS.md` and `docs/PROVENANCE.md`. The project acknowledges prior
Pumpkin exposure; this delivery makes no legal clean-room claim. No Pumpkin
implementation, decompiled source, JARs, captured traffic, extracted assets or
generated vanilla data was read or imported for these changes.

Consulted on 2026-10-11: [wiki.vg's historical Data types description, maintained
by #mcdevs and archived by c4k3](https://c4k3.github.io/wiki.vg/Protocol.html#Data_types).
It supplies evidence for UTF-8 strings prefixed by byte-length VarInt and separate
text/byte bounds. The page identifies Java 1.12.2, so it supplies no Java 26.3
evidence. Its scalar-value wording does not establish this milestone's UTF-16
measurement policy. Rust code and string boundary examples were independently
authored; no specification pseudocode was translated. Existing published VarInt
vectors retain #mcdevs attribution in `tests/wire_contract.rs`.

Test source covers exact independent caps, BMP and supplementary text, empty text,
borrow identity, trailing fields, malformed prefixes, partial fields, invalid
UTF-8 classes, cap overflow avoidance, retry after failure, nonminimal prefix and
embedded NUL. Compile results are recorded below; test bodies must not execute.

Signed i32 source cases cover zero, a positive byte-order example, -1, both signed
extremes, each incomplete prefix and preservation of following bytes.

Initial `cargo check --offline -j 2 -p ironleaf-wire --tests` was blocked by
workspace construction: the world crate had no target yet. Further compile
checks were handed to integration after it completes the workspace. No tests,
servers, clients or other runtime checks were executed.
