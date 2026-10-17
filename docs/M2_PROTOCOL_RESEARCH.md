# M2 Java 26.3 handshake/status research

Research date: 2026-10-11. This is an evidence-gap report, not a supported
release profile. No numeric protocol, packet ID or selector is inferred here.
The authored experimental session remains caller-profiled. A release identity
alone cannot establish packet layout or interoperability.

## Public source ledger

| Source | Evidence established | Scope limit |
| --- | --- | --- |
| [Mojang Java Team: Minecraft Java Edition 26.3](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3) | Official release announcement, published 2026-09-15 | The inspected announcement supplies no client handshake/status wire schema. Its protocol section concerns server management, not this session. |
| [Mojang version manifest](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) | Lead's prior read identifies an official release entry and linked metadata; this worker did not repeat the request | Identity/descriptor metadata is not packet schema evidence. Lead owns exact metadata/archive identity evidence. |
| [Official 26.3 release descriptor](https://piston-meta.mojang.com/v1/packages/702fe59163c6ee6578607daa85811d9bc9c7cc40/26.3.json) | Lead verified descriptor identity and server artifact size/SHA1 | No packet field/ID/limit schema established by this descriptor. |
| [Historical #mcdevs Handshake description, c4k3 archive](https://c4k3.github.io/wiki.vg/Protocol.html#Handshake) | Historical public description of field order/types | The page explicitly targets Java 1.12.2. Its numbers and limits are not Java 26.3 proof. |
| [Historical #mcdevs Server List Ping description](https://c4k3.github.io/wiki.vg/Server_List_Ping.html) | Historical request/JSON response/ping/pong concepts | No Java 26.3 applicability established; version-specific fields, selectors and limits remain unresolved. |
| [Minecraft Wiki Java Edition protocol](https://minecraft.wiki/w/Java_Edition_protocol) | None in this task | Access was denied by robots policy / retrieval failed. No contents were verified or treated as evidence. |
| [IETF RFC 8259, sections 7 and 8.1](https://www.rfc-editor.org/rfc/rfc8259) | JSON string escaping rules and UTF-8 interchange encoding | Supports JSON syntax review only, not Minecraft status fields or release compatibility. No grammar/code components were copied. |

The official announcement's server-management changes do not prove a client
wire protocol value. An announced multiplayer-menu status bug fix likewise
does not supply packet fields. Absence of schema in the inspected sources is a
research limitation, not evidence that the historical format stayed unchanged.

The lead separately reported verified metadata-only archive evidence:
server artifact SHA1 `33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c`, size 62,294,556
bytes; nested server `version.json` SHA256
`70444a856374443fbd57e4b23e9acfdd50309b25906ced3e3cf658abf25dd3ae`.
That JSON identifies release `26.3`, `protocol_version` 777, `world_version`
5023, Java 25 and stable true. These are lead-verified identity metadata,
not values inferred by this research worker; no duplicate archive lookup was
performed. Protocol 777 alone cannot establish any of the packet schemas below.
World version is likewise not a world-format implementation contract.

## Required release schema evidence

Every filled value needs a public format-specification URL or independently
documented user-owned observation with precise release identity, direction,
state and byte boundaries. Preserve observation origin and hash without importing
implementation code. Record conflicting evidence rather than selecting familiar
historical values.

| Schema element | Required evidence | Current state |
| --- | --- | --- |
| Protocol identity | Official release metadata identity plus independently verified network protocol identity | Lead verified version.json protocol_version 777; identity metadata only |
| Packet IDs | Handshake serverbound; status request/ping serverbound; response/pong clientbound, each explicitly tied to 26.3 | Unresolved |
| State selectors | Status/login values and any additional accepted intentions | Unresolved |
| Handshake fields | Exact order, encoding, port width, address rules, treatment of unknown/mismatched protocols and trailing bytes | Historical shape only; 26.3 unresolved |
| Request and ping | Payload sizes, sequencing, echo representation and repeated/early packet behavior | Historical shape only; 26.3 unresolved |
| Response JSON | Required/optional keys, text component representation, samples policy, version/count types and any newer flags | Experimental structured subset only; 26.3 unresolved |
| Bounds | Frame body bytes, prefix length, address bytes and character measurement, response JSON bytes and character measurement | Caller policy only; 26.3 unresolved |
| Malformed-input rules | Nonminimal/overflow VarInts, malformed UTF-8, partial vs complete malformed payloads, invalid selectors | Strict original policy only; 26.3 unresolved |

Current `ExperimentalSchema` contains only two next-state selectors and five
packet IDs, including handshake. If release evidence establishes another intention or status field,
the frozen interface must be reviewed before any support claim. Its exact-match
protocol requirement, UTF-16 text measurement, bounded plain-text description,
empty sample and online<=maximum rule are original policies. They are not made
release-compatible by changing a protocol number.

## Next user-run evidence scenario

This is a proposed later scenario for the human owner; it was not executed and
does not authorize agents to launch a client/server, perform a join or run tests.

1. After the owner selects a lawful existing Java 26.3 installation, record its
   official descriptor identity and the environment used. Avoid extracting code,
   assets, registry data or implementation classes.
2. In an isolated owner-controlled status-only exchange, record bounded packet
   bytes and direction for handshake, request, response, ping and pong. Record
   connection lifecycle and the exact protocol identity asserted by the client.
   Use synthetic non-personal address/text and no player identities.
3. Annotate packet boundaries, IDs, selector and field byte spans from the
   owner's observations, then compare against independently cited public format
   descriptions. Capture ordinary exchanges first; release limit behavior needs
   separately authorized boundary observations or a release-specific public spec.
4. Review evidence and provenance before encoding any release schema. Compile
   authored conformance source separately. A successful status exchange supports
   only that status scenario; it provides no login, gameplay, world-format or
   general Minecraft support claim.

## Provenance and incidental exposure

Broad search returned unwanted snippets from Pumpkin's conceptual networking
documentation and a site explicitly labeled a decompiled Java 26.3 class. The
search result included a few package/import lines; neither page was opened, no
full implementation was inspected, and no contents were copied or used as schema
evidence. Other implementation/mapping search hits were not opened or relied on.
This exposure is recorded accurately; no legal clean-room claim is made.

No Minecraft archive, JAR, source implementation, generated release data or assets
were fetched/imported by this research worker. Official prose, historical public
format descriptions and the JSON standard are the cited materials. No tests,
clients, servers, or other runtime checks ran. The lead's separate archive identity
work is outside this worker's evidence scope.

## Read-only integration review

Reviewed the lead's `ironleaf-wire/src/profile.rs` identity addition: its
`ReleaseIdentity` is separate from a supported `VersionProfile`; `resolve` still
returns `EvidenceRequired`. No packet support follows from the identity API.

Reviewed the world team's original `ironleaf-world/src/snapshot.rs` codec:
input bytes, entry count and checked 24+10*n size are independently bounded;
exact-buffer validation precedes a fallible staging reservation. Fixed-width
fields use checked slice ranges. Strict canonical order rejects duplicate or
descending entries; invalid horizontal locals and redundant defaults are errors.
Encoding validates all entries before allocation. Decoding performs no live-world
mutation. No blocking malformed-input bound finding arose from source review.
Decoded tuple storage can consume more bytes than its serialized entry width;
the separate entry cap bounds that allocation. These are source-review findings,
not executed tests or vanilla persistence compatibility evidence.
