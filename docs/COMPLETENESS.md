# Java 26.3 completeness matrix

Statuses separate authored code, compilation, and user-owned runtime acceptance.
No row claims compatibility from compilation. Generic mutation infrastructure is
not a substitute for implementing Minecraft rules. Current authority forbids
automated runtime/unit/regression/oracle checks, so final parity acceptance must
remain pending even as implementation proceeds.

| Behavioral area | Implementation | Compile status | Runtime/26.3 acceptance |
| --- | --- | --- | --- |
| Exact release/protocol identity | Verified official metadata: protocol 777, world data version 5023; profile fails closed | Passed check/clippy; test source compiled only | Identity established; schemas/runtime compatibility unverified |
| Primitive VarInt/fixed-width/string encoding | Original bounded codecs | Passed check/clippy; test source compiled only | Historical generic spec only; policy differences unresolved |
| Uncompressed framing | Borrowed decoder, bounded encoder | Initial library/test source checked | Unverified; version limits unresolved |
| Compression/encryption/transport | Not implemented | N/A | Missing |
| Status/login/configuration/authentication | Experimental schema-driven handshake/status; login and later states absent | M1 compile evidence in VALIDATION.md | No verified 26.3 schema; runtime acceptance missing |
| Registries and data packs | Not implemented | N/A | Missing lawful release data provenance |
| Chunk coordinate and resident state ownership | Original resident store plus validated snapshot restore | Passed check/clippy; test source compiled only | Not a vanilla world implementation |
| Internal snapshot serialization | Bounded original ILCS v1 codec plus atomic decode/restore | M2 compile evidence in VALIDATION.md | No vanilla format or durability claim; assertions unexecuted |
| Uncompressed NBT structure/views | Borrowed bounded parser/views, named/unnamed modes and internal frame integration | M4 compile evidence in VALIDATION.md | Historical format only; release schema unverified |
| Modified UTF-8 | Bounded validation and canonical raw UTF-16 writer; fallible scalar inspection | M4 compile evidence in VALIDATION.md | Public encoding API based; not runtime/release acceptance proof |
| Original chunk NBT record | Strict paired reader/writer with atomic resident restore | M5 compile-only evidence in VALIDATION.md | No vanilla layout or durable file I/O; assertions unexecuted |
| Original host persistence/edit checkpoints | Bounded trusted-root ILCF store, generation checks, one-chunk editor and checkpoint/reload boundary | M6 compile-only evidence | Windows directory sync unconfirmed; runtime/crash recovery unproved; no vanilla mapping |
| Vanilla region/persistence/recovery | Not implemented | N/A | Missing format/recovery implementation |
| Terrain/noise/biomes/structures/lighting | Not implemented | N/A | Missing specified algorithms and lawful data |
| Tick ordering and block mutation infrastructure | Original ordered commands plus bounded FIFO | Passed check/clippy; test source compiled only | Not Minecraft tick rules |
| Movement/collision/physics/prediction | Not implemented | N/A | Missing |
| Inventory transaction infrastructure | Original bounded transfer implemented | Passed check/clippy; test source compiled only | Not Minecraft item/container rules |
| Items/crafting/loot/recipes | Not implemented | N/A | Missing lawful data and rules |
| Entities/AI/combat/spawning | Not implemented | N/A | Missing |
| Scheduled/random ticks/redstone/fluids | Not implemented | N/A | Missing |
| Commands/permissions/chat/scoreboard | Not implemented | N/A | Missing |
| Dimensions/weather/time/world border | Not implemented | N/A | Missing |
| Client-visible sounds/particles/UI | Not implemented | N/A | Missing |
| Bedrock adapter/shared simulation mapping | Planned after Java slices | N/A | Missing |
| Original mod API | Planned after stable domain contracts | N/A | Missing |

Complete means all claimed supported areas have release-specific documented
contracts, integrated implementation, reviewed provenance, compile evidence and
owner-supplied runtime acceptance. Unsupported areas remain visible here. No
blanket claim that all Java behavior is supported may be made from this matrix.

Next sequence: a bounded original host application lifecycle for load/edit/event/
checkpoint/unload with operator-visible failures, keeping dirty discard explicit.
Release packet/schema research remains separate. No unverified profile activates.
Compile fixtures only; the owner supplies runtime/filesystem/crash acceptance.
