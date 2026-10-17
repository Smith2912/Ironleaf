# M4 modified UTF-8 and typed inspection evidence

Research date: 2026-10-11. The two validation modes are experimental API contracts,
not assertions about Java 26.3 NBT. Protocol identity 777 and world data version
5023 remain identity metadata, not packet schemas.

## Primary public contracts

[Oracle Java SE 25 DataInput, Modified UTF-8](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#modified-utf-8)
describes canonical encoding. [Its readUTF contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#readUTF())
describes decoder acceptance by byte-group patterns. The documented decoder has
no minimum-value checks for two/three-byte groups and accepts raw zero in a
one-byte group. This acceptance inference is distinct from canonical encoding.

| Input characteristic | Canonical mode | DataInputCompatible mode |
| --- | --- | --- |
| Raw byte 00 | Reject | Accept as NUL |
| NUL C0 80 | Accept | Accept |
| Other overlong two/three-byte groups | Reject | Accept with valid continuation groups |
| Standard four-byte UTF-8 | Reject | Reject |
| Supplementary character | Two three-byte surrogate units | Same representation accepted |
| Isolated surrogate unit | Preserve as u16 | Preserve as u16 |
| Truncation/invalid continuation | Reject | Reject |

Oracle's per-group decoder contract contains no surrogate-pair validation. Unit
preservation therefore follows that contract; it does not guarantee Unicode
scalar validity. [Oracle Character's UTF-16 API](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Character.html#toChars(int))
documents supplementary surrogate pairs and APIs that account for unpaired units.
[Rust decode_utf16](https://doc.rust-lang.org/std/char/fn.decode_utf16.html) yields
an error for each unpaired surrogate. Keeping those errors as iterator Results
avoids silent replacement. These public API descriptions supply encoding evidence
only; no Minecraft implementation was inspected or translated.

The names Canonical and DataInputCompatible distinguish contracts explicitly.
Neither should be selected silently based on a packet release label. Limits
measure bytes and UTF-16 units, not graphemes or Unicode scalars. Canonical byte
encoding can still represent an ill-formed UTF-16 sequence.

## Typed-view interpretation

Physical compound order and duplicate names are preserved by the intended views.
Raw-byte `find_first` means first physical match; `find_unique` rejects multiple
raw matches. These are original inspection APIs. They establish no Minecraft
duplicate-key resolution or text normalization rule. Canonical and compatible
text byte sequences can decode to the same UTF-16 units while remaining distinct
raw names; raw lookup must not silently collapse them. Scalar inspection should
be an explicit step after byte-group validation, with unpaired-unit errors.

## Release applicability remains blocked

Known exact public release URL:
[Official Minecraft Java Edition 26.3 announcement](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3).
It confirms release context but supplies no inspected client handshake/status
packet field/ID/selector or limit contract. Its server-management protocol
section does not establish the client protocol. The
[historical #mcdevs handshake description](https://c4k3.github.io/wiki.vg/Protocol.html#Handshake)
and [status description](https://c4k3.github.io/wiki.vg/Server_List_Ping.html)
remain historical shape evidence only. Known Minecraft Wiki protocol/NBT URLs
were inaccessible in M3; no unverified content is promoted here.

Release packet IDs, selectors, field order/types, malformed acceptance, address
and JSON limits, root mode and actual NBT string encoding remain unresolved.
Resolvers should remain `EvidenceRequired`; the text mode's Java API compatibility
name must not be presented as Java 26.3 Minecraft interoperability.

## Proposed narrow human evidence

No observation was executed. Later the owner can record a synthetic bounded
status-only exchange from an identified lawful 26.3 installation, annotating
direction, packet/field boundaries and lifecycle. It proves only observed status
behavior. NBT encoding needs a separate contextual synthetic observation with NUL,
a supplementary pair and a deliberately isolated surrogate if supported tooling
permits it. Ordinary writer output establishes an encoding choice, not decoder
acceptance of malformed/noncanonical bytes. Such acceptance requires separately
authorized boundary observations or a release-specific public contract. Do not
import game code, world content, assets, generated registries or unrelated data.

## Provenance and execution limits

Only exact known public API/specification/release URLs were consulted; no broad
searches or implementation/mapping/decompilation links were followed. Oracle API
prose includes illustrative group-decoding expressions; none were copied or
translated. Text/view implementations are independently authored by their owning
workers and reviewed read-only. No archives, assets or generated data were read
or imported. Prior exposure remains documented; no legal clean-room claim is made.
No compiler, tests, client/server runtime, installs or profile enablement occurred.

## Read-only authored-source review

Reviewed `ironleaf-nbt/src/text.rs`, `src/views.rs`, and synthetic `tests/text.rs`
without executing them. No blocking algorithm or bounds finding arose.

The validator checks entire raw body bytes before scanning. It counts one unit
per accepted group and checks the unit cap before the next group's validity.
Declared prefixed-byte excess wins before missing-body errors. Within a complete
body, exhausted unit budget wins before malformed-group diagnosis; a short group
is reported truncated before checking available continuation bytes. These error
precedences are original API policies, not Java exception-equivalence claims.
Text error offsets are body-relative, excluding the two-byte field prefix.

`read_prefixed_mutf8` clones the reader, validates exactly the declared body and
commits only on success. Its byte cap covers that field body rather than trailing
transport input. The outer caller still bounds frames. Private validated views
support exact-size fused unit iteration; compatible group decoding also covers
every canonical validated group. Scalar conversion uses fallible `decode_utf16`
with no replacement or String allocation. Unit equality compares decoded u16
sequences and can intentionally regard distinct accepted bytes as equal; raw NBT
lookup does not use it implicitly.

Typed container wrappers have private fields and are created after full structural
validation. Lazy boundaries reuse the original traversal with absolute depth and
root limits. Restarted per-child tag checks do not bypass the initial complete
root validation. Iterators preserve physical order and fuse on end/error.
`find_first` returns the first exact raw match; `find_unique` scans children and
returns a duplicate error for multiple exact matches. Array indexing uses checked
offset multiplication/addition and typed big-endian values; floats preserve bits.
No view performs text decoding, normalization or heap allocation. Repeated scans
remain caller-controlled work; these views make no constant-time lookup claim.

A minor documentation wording issue was reported: “UTF-16 validity does not imply
scalar validity” should say validated byte groups may contain unpaired UTF-16
units. Well-formed paired UTF-16 does decode to scalars. This wording does not
affect the reviewed algorithm or mode contracts. The lead owns any correction.
