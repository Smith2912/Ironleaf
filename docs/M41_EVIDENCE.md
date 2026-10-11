# M41 nested codec evidence and provenance

The five implemented directional payload facts are the parent's bounded2026-10-11
handoff recorded exactly in [M41_CONFIG_FACTS_RELAY.md](M41_CONFIG_FACTS_RELAY.md).
It reports agreement between the existing pinned mj41/Dallas derived references.
No full schema, generated registry assets/data, implementation source or archive
was retrieved or imported by this worker. Agreement is candidate evidence, not
official conformance, lawful dataset permission or a clean-room assertion.

CB07 optional registry values use Boolean presence and unnamed network NBT;
CB0e carries nested registry/tag/VarInt-ID lists. CB08 has Boolean optional UUID;
CB09 has UUID, URL32767/hash40 strings, required and prompt-presence Booleans,
optional component-shaped unnamed NBT. CB10 has VarInt count<=32 and key128/value4096.
String maxima use UTF-16 units plus independent3x UTF-8 byte bounds. NBT u16-length
modified UTF-8 name/string fact is parent-reported; body tag/component semantics,
numeric registry meaning, omission, bootstrap order and consent are not supplied.

The existing original NBT parser and text validators draw on historical public
[NBT format prose](https://c4k3.github.io/wiki.vg/NBT.html#Specification) and
[Java25 DataInput modified UTF-8 prose](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/io/DataInput.html#modified-utf-8).
These existing sources are reused by citation only, not freshly fetched here;
they independently support format/decoder concepts rather than26.3 packet proof.
DataInputCompatible acceptance, all nonzero structural root types, per-level and
aggregate caps are explicit original policies. NbtValue is opaque validated
structure; a scalar/string root does not establish a valid prompt component.

Private validated views preserve ordered duplicates and raw NBT bytes. Encoding
canonicalizes outer Boolean/string/list prefixes without rewriting compatible
NBT text. A valid resource URL/hash/UUID layout does not establish URL safety,
authenticity, consent or fetch permission. No service/provider/socket operation,
new dependency install, cipher, compression or authentication completion occurs.
Only the existing internal ironleaf-nbt dependency is used; parent owns its manifest.

Concrete next seam: a pure adapter can consume a caller-supplied registry-entry
view and an explicit independently owned state-to-entry association to describe
an original resident section. It must refuse missing/ambiguous mappings and
unavailable chunks, retain bounded source observations and return proposed data
only. Neither a registry entry name nor an opaque original BlockState establishes
vanilla numeric IDs, dimension/chunk wire layout, light data or a play packet.
Lawful release registry contents and exact projection/packet contracts remain
separate evidence gates; no mapping or playable support is inferred here.
