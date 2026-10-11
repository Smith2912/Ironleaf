# M41 finite configuration facts relay

On 2026-10-11 the parent supplied this additional bounded agreement relay from
the same pinned derived references recorded in M39_CONFIGURATION_EVIDENCE:
[mj41 tree bb8bb65f2eb6b959ee5661c8925eef11a67e2104](https://github.com/mj41/mc26-data/tree/bb8bb65f2eb6b959ee5661c8925eef11a67e2104)
with named packet-schema/table files and
[Dallas protocol revision924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2](https://github.com/DallasCarraher/minecraft-data/blob/924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2/data/pc/26.3/protocol.json).
This worker did not retrieve files, import generated schema/data or execute code.
The relay supplements frozen M39 evidence; it does not extend M39 production.
Agreement between sources with derived provenance remains a reference candidate,
not independently established official conformance or dataset permission.

All IDs below are clientbound hexadecimal. Ordered facts exactly relayed:

| ID | Ordered fields / bounded facts |
| --- | --- |
| 07 registry data | Identifier registry; nonnegative VarInt entry count; entries: Identifier name, Boolean presence, optional unnamed network NBT value. Presence is Boolean, not a TAG_End sentinel. |
| 0e tags | VarInt registry-group count; groups: Identifier registry, VarInt tag count; tags: Identifier name, VarInt entry-ID count, VarInt numeric entry IDs. Duplicate/order semantics unproved. |
| 08 resource-pack removal | Boolean presence; optional UUID16. Absence/scope/removal effects not established by layout. |
| 09 resource-pack addition | UUID16; String32767 URL; String40 hash; Boolean required; Boolean prompt presence; optional component-shaped unnamed network NBT prompt. |
| 10 report details | VarInt count <=32; entries String128 key then String4096 value. |
| 11 server links | List entries: Boolean selects known-type enum versus component NBT label, then URL string. Ten known types reported from BUGREPORT through ANNOUNCEMENTS; exact numeric mapping not supplied and gated. |

Identifiers retain M39 string framing with grammar separate. String maxima count
UTF-16 units with independent three-times UTF-8 byte bound. UUID framing and
Boolean nonzero decode/canonical zero-one encode remain the previous candidate
primitive facts. The parent additionally reports NBT names/strings use u16 byte
length and modified UTF-8; this does not choose canonical versus decoder-compatible
acceptance, valid component grammar or typed registry-value schema.

Still needed before the next original typed subset: exact server-link numeric enum
mapping, Boolean branch polarity and URL cap; server-link count framing;
per-level and aggregate tag/registry original operator caps;
allowed NBT roots/tag types/component forms and bounded traversal policy. Zero,
negative or duplicate numeric entry meaning is not established by VarInt framing.
No valid registry contents, pack omission/matching, bootstrap sequence, consent,
URL fetching, cookies, transfer trust, negotiation or play progression is proved.
CB13 dialog and SB08 custom-click discrepancies remain unresolved. No URL is
fetched and no authentication/configuration gate or transport is activated.
