# M3 NBT structure and release schema evidence

Research date: 2026-10-11. This report separates historical format evidence,
Java API encoding evidence and original parser policy. It enables no packet
profile or world format. Verified protocol identity 777 and world data version
5023 do not establish handshake/status schemas or release NBT field usage.

## Exact public sources

| Public source | Evidence used | Scope limit |
| --- | --- | --- |
| [Historical #mcdevs NBT specification, archived by c4k3](https://c4k3.github.io/wiki.vg/NBT.html#Specification) | Named compound file root, typed named children, nameless list payloads, numeric widths, u16 string byte length and signed collection counts | Historical public format description, not Java 26.3 proof. No linked implementations or example downloads were opened. |
| [Oracle Java SE 25 DataInput modified UTF-8 API contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#modified-utf-8) | Modified UTF-8 differs for NUL and supplementary characters | Java API mechanics do not prove that any Minecraft NBT field uses this encoding. |
| [Oracle DataInput.readUTF API contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#readUTF()) | Two-byte unsigned length measures following encoded bytes | No NBT release linkage or decoder implementation imported. |
| [Official Minecraft Java Edition 26.3 announcement](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3) | Official release prose and technical change context | No handshake/status packet schema found; server-management protocol is distinct. No binary link followed. |
| [Minecraft Wiki handshaking](https://minecraft.wiki/w/Java_Edition_protocol#Handshaking) and [NBT format](https://minecraft.wiki/w/NBT_format) | None verified | Direct retrieval failed; inaccessible contents are not evidence. |

The historical description specifies big-endian PC numbers and compound End
markers. It does not establish the intended network-root variant, and its UTF-8
wording does not resolve modified UTF-8 release behavior. Oracle documents
two-byte encoded NUL, supplementary surrogate pairs, and one-, two- and three-byte
groups. That encoding distinction supports avoiding an assumed Rust UTF-8 decoder
for NBT text, without establishing which encoding 26.3 uses.

## Parser modes and original policies

The intended parser is a borrowed structural scanner of uncompressed input,
not a value tree, text decoder, semantic world loader or packet handler. Modes
must be caller-selected; byte-based guessing could confuse an absent name header
with an empty name or payload.

| Mode/policy | Contract and evidence | Compatibility limit |
| --- | --- | --- |
| Named compound file root | Historical file shape begins with a compound and its name header | No complete 26.3 file schema or durability claim |
| Explicit unnamed network root | Original separate entry mode omits the root name header | No retrieved source establishes its root types or applicability to 26.3 packets |
| Raw name/string bytes | Borrow exact u16-length bytes under a caller byte cap | Structural success validates no encoding, text meaning, scalar count or UTF-16 unit count |
| Strict negative-list rejection | Original bounded-input policy | Historical spec permits negative/zero empty lists and any element type then; negative rejection is a deliberate deviation |
| Empty-list element type | Its acceptance rule must be documented separately | Rejecting an unknown element type for zero elements is also stricter than the historical description |
| Depth/tag/collection limits | Caller caps and an implementation recursion ceiling if recursive | Operational limits, not release maxima; counting of list elements and terminators must be explicit |
| Trailing input | Exact document versus consumed-prefix parsing must be explicit | Prefix success certifies neither the rest of a packet nor an entire file |

Unlike the earlier wire string reader, which validates standard UTF-8 and counts
UTF-16 units, the NBT scanner should measure bytes without choosing a decoder.
A raw view can contain bytes invalid under standard or modified UTF-8. Future
text decoding needs a separate reviewed contract.

## Release requirements remain unresolved

The accessible sources supply no 26.3 packet IDs, selectors, field layouts,
string maxima, malformed-input rules or status JSON requirements. The packet
profile and schema resolver should remain `EvidenceRequired`. The announcement
mentions a new level.dat history field; this does not establish root framing,
compression, string encoding or a complete file schema.

Before resolving a profile, obtain release/state/direction-specific public format
citations or reviewed human-owned observations for each packet ID and selector.
Verify ordered field widths and response JSON independently of metadata identity.
Establish byte/character/count limits and malformed/sequence rules, distinguishing
original operational caps from release requirements. For an NBT-bearing field,
also establish surrounding framing, compression, root naming/type and encoding.
A generic NBT description does not authorize release integration.

## Proposed narrow human observation

These scenarios were not executed. Agents remain under the no-runtime rule.

The owner can later use a lawful existing identified 26.3 installation for an
isolated status-only exchange with synthetic non-personal data. Record bounded
bytes/directions for handshake, request, response, ping and pong; annotate field
spans and release identity before entering schema values. This supports only the
observed status scenario, not login or gameplay.

NBT needs a separate narrowly authorized observation because status alone proves
no NBT usage. If ordinary supported tooling lets the owner create a synthetic
document or field, record bounded uncompressed bytes and context. A minimal
name/string pair with NUL and a supplementary character distinguishes standard
from modified UTF-8; annotate root type and name-length presence separately.
Do not collect real world content, assets, code or generated registries. A small
sample does not establish collection limits or a whole release schema.

## Provenance

M3 used direct known public URLs, not broad searches. The retrieved NBT page
contains historical textual examples and implementation/file links; no examples
were imported as fixtures, links followed or files downloaded. Oracle's API page
includes illustrative decoding expressions; none were copied or translated.
Lead/world author the original parser. M2's incidental search exposure remains
recorded in [M2_PROTOCOL_RESEARCH.md](M2_PROTOCOL_RESEARCH.md); no legal clean-room
claim is made. No archives, mappings, decompilations, assets or generated data
were inspected/imported. No compiler, tests, clients, servers or installs ran.

## Read-only parser review

Reviewed `ironleaf-nbt/src/lib.rs` and its synthetic `tests/nbt_contract.rs` source.
No blocking source issue found. `parse_reader` clones caller state and commits
only after complete traversal; every error leaves the reader unchanged. The byte
cap applies to all remaining input, including trailing bytes. `parse_prefix`
returns consumption while `parse_exact` rejects trailing data.

The scanner uses no heap structures. Recursion is bounded by a validated hard
ceiling of 64 with root-inclusive depth. Tag budget includes the root, compound
children and list payloads; End markers and individual array values are excluded.
Collections independently cap list/array lengths and each compound's child count.
Array byte widths use checked multiplication, and every read uses checked slices.
Bound checks precede child-name/payload traversal. Each compound iteration consumes
input, and list iteration is preflighted against available tag budget.

Names/string bodies borrow raw input. Duplicate compound names are permitted
without interpretation. NamedFile requires compound root; UnnamedNetwork accepts
any known non-End root without a name header. Unknown empty-list type rejection
and negative-count rejection are strict original policies. No text validity,
duplicate-name semantics or release applicability follows from structural success.
Hard-depth stack behavior and synthetic cases have source evidence only; no
runtime or conformance checks were performed.
