# Packet evidence ledger

Retrieval date: 2026-10-11 UTC. This distinguishes public format descriptions,
official identity and release packet evidence. Nothing activates a 26.3 schema.
Historical numeric values below belong only to their archive's stated scope.

## Exact source attempts

| Exact public URL tried | Retrieval result | Applicability |
| --- | --- | --- |
| [Protocol archive](https://c4k3.github.io/wiki.vg/Protocol.html) | Accessible prose/tables, oldid 14204 | Explicit 1.12.2/protocol 340; archive publication date unverified |
| [Server List Ping archive](https://c4k3.github.io/wiki.vg/Server_List_Ping.html) | Accessible prose/tables, oldid 14011 | Historical post-1.7 description linked by Protocol; no verified 26.3 applicability |
| [Minecraft Wiki protocol](https://minecraft.wiki/w/Java_Edition_protocol) | Internal Error, no contents verified | No packet facts; earlier retrieval/robots denial not bypassed |
| [Minecraft Wiki packets](https://minecraft.wiki/w/Java_Edition_protocol/Packets) | Internal Error, no contents verified | No handshake/status/login/configuration/play evidence |
| [Official Java 26.3 article](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3) | Accessible technical/management sections inspected | Separate server-management protocol 3.1.0; no inspected client packet contract |
| [Official version manifest](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) | Lead's M2 verified retrieval; not repeated here | Identity/linkage only |
| [Official descriptor](https://piston-meta.mojang.com/v1/packages/702fe59163c6ee6578607daa85811d9bc9c7cc40/26.3.json) | Lead's M2 verified retrieval; not repeated here | Metadata identity protocol 777/world 5023, not packet schema; exact provenance retained in M2/PROVENANCE |

No broad implementation queries, denied implementation fetches, mappings or game
archives were used. Public Protocol output included VarInt/coordinate pseudocode:
exposure acknowledged, none copied/translated or used for implementation here.
SLP returned illustrative JSON/legacy dumps and example-code links; no linked
implementation was opened or data imported. Historical specification attribution
is #mcdevs. No legal clean-room claim is made.

## Supported historical facts: 1.12.2 archive only

| Area | Historical direction/payload/transition |
| --- | --- |
| [Handshake](https://c4k3.github.io/wiki.vg/Protocol.html#Handshake) | Serverbound 0x00: Protocol Version VarInt, Server Address String(255), Server Port unsigned short, Next State VarInt; 1=status/2=login. No clientbound handshake. |
| [Status](https://c4k3.github.io/wiki.vg/Protocol.html#Status) | Serverbound request 0x00 empty, ping 0x01 Long; clientbound response 0x00 String(32767), pong 0x01 echoed Long. |
| [Login](https://c4k3.github.io/wiki.vg/Protocol.html#Login) | Serverbound start 0x00 Name String(16), encryption response 0x01 length-prefixed secret/token arrays. Clientbound encryption request 0x01 Server ID String(20)/key/token arrays; success 0x02 UUID String(36)/Username String(16); compression 0x03 VarInt threshold. Compression precedes success; success enters play. |
| Configuration | No configuration-state schema established by this archive. |
| [Play](https://c4k3.github.io/wiki.vg/Protocol.html#Play) | Clientbound Join Game has entity/gamemode/dimension/difficulty/player-count/level-type/debug fields; Chunk Data has coordinates, section mask, byte data and NBT block entities. |

Historical strings use UTF-8, a byte-count VarInt and character/byte caps; that
wording does not establish release UTF-16 measurement.

[Historical SLP](https://c4k3.github.io/wiki.vg/Server_List_Ping.html#Response)
describes `version.name/protocol`, `players.max/online/sample`, chat-object
`description` and optional `favicon`; sample is described as required but may be empty. Request/response can
be followed by ping, echoed pong and closure, with historical timing caveats.
Its negative-protocol version-discovery convention differs from the experimental
exact-match policy. These concepts are not a 26.3 contract.

## Actionable 26.3 evidence requirements

Every entry needs an explicit release-specific public specification or separately
authorized owner observation, including direction, state and framing. Historical
values above cannot fill these cells merely because names look familiar.

| Area | Missing IDs/selectors/directions | Missing payload/limit/transition evidence |
| --- | --- | --- |
| Handshake | Serverbound ID; all intention selectors; clientbound/legacy behavior | Order/encodings, address byte/unit cap/extensions, port width, mismatch/trailing-byte policy, resulting state |
| Status request/response | Serverbound request/clientbound response IDs | Request size/repetition/order, JSON required/optional keys/text component/count/sample/favicon/flags, UTF-8 byte/unit/frame caps, timing/closure |
| Ping/pong | Both IDs and directions | Width/echo, early/repeated acceptance, close-after-pong and response-only disconnect |
| Login | All packets in both directions, disconnect/auth/negotiation | Name/UUID/properties shapes/caps, crypto/auth, compression switch, acknowledgement order, exact next state |
| Configuration | Full inventory/directions, enter/finish/re-enter acknowledgements | Registry/data-pack schema/provenance, features/resource packs, cookies/custom payloads if present, array/field caps, play transition |
| Play bootstrap/world sync | Join, keepalive/teleport acknowledgements, chunk/entity/block identifiers | Dimension/registry references, positions, chunk/light/height/block-entity encoding, initialization/resync order |
| Play actions/recovery | Movement/interactions/inventory/chat/commands/disconnect in both directions | Action validation/sequencing, items/containers, prediction/correction, limits, malformed policy, reconnect recovery |
| Shared transport | Framing and negotiated compression/encryption | Body/prefix limits, overflow/nonminimal VarInts, partial frames, threshold/decompression caps, encryption boundary |

Do not fill registry/recipe/worldgen data from a trace without separate rights and
provenance review. One ordinary success cannot establish malformed/boundary rules.

## Lawful next evidence path

The parent can first accept an owner-provided public 26.3 format document with
exact URL, revision/date, release applicability and permission scope; annotate
individual fields and conflicts. Inaccessible pages supply nothing until their
actual contents are retrieved.

Alternatively, separately authorized owner-controlled status observation should
record release identity, direction/state, bounded field/framing spans, selector,
JSON metadata and closure timing with synthetic non-personal text. Preserve
origin and evidence hash. No exchange is authorized/executed here. Login,
configuration and play observations require their own authorization/privacy/data
scope. Status-only evidence supports only observed status scenarios, not blanket
profile activation.

## M9 pending parent research pointer

The parent reported [minecraft-data issue 1299](https://github.com/PrismarineJS/minecraft-data/issues/1299)
as an identity discussion and [PR 1300](https://github.com/PrismarineJS/minecraft-data/pull/1300)
as a scaffold copied from 26.1, insufficient for 26.3 schema proof. The parent is
separately checking [PR 1301](https://github.com/PrismarineJS/minecraft-data/pull/1301)
at reported pin `924e26d` and its provenance. In M9 these URLs/content were not browsed,
imported or adopted by this worker; retrieval status was pending parent verification,
not an accessible-primary-schema entry. No packet fact or permission grant follows
from this pointer. Any later admission needs the parent's exact verified revision,
derivation/license and evidence scope before changing the release-blocked policy.

## M10 narrowly authorized reference lookup

On 2026-10-11 the parent explicitly authorized small factual handshake/status
reference lookup, not implementation import or generated-data vendoring. The
[pinned mj41 tree](https://github.com/mj41/mc26-data/tree/bb8bb65f2eb6b959ee5661c8925eef11a67e2104)
returned a restricted-URL fetch error. Its [pinned public protocol prose](https://raw.githubusercontent.com/mj41/mc26-data/bb8bb65f2eb6b959ee5661c8925eef11a67e2104/docs/protocol.md)
was accessible. It claims 26.3/protocol 777/world 5023/Java 25, extraction
2026-10-07 and extractor `97c45e4f87c8`, with the official server SHA1. Its narrow
candidate description gives serverbound handshake `minecraft:intention` ID 0,
selectors 1=status, 2=login, 3=transfer-to-login; initial handshake state, a
three-byte frame prefix and body range 1..2097151. The inspected prose does not
list the full address/port payload or status IDs/fields. Those remain unfilled.

The parent verified an MIT file but reports bytecode/data-derived generation and
235 JSON packet records; prose counts 20/141 versus JSON 21/144 demonstrate stale
documentation. These parent-reported facts were not independently re-extracted.
MIT presence does not establish permission for underlying Mojang content or make
the claimed schema official/complete. No complete JSON was retrieved or vendored.
Rendered prose included derived method/bytecode summaries and unrelated primitive
descriptions incidentally; no implementation source was opened, copied or translated.

[PR 1301's public conversation](https://github.com/PrismarineJS/minecraft-data/pull/1301)
was accessible. It explicitly attributes fixes to live observations plus official
server decompilation and describes remaining opaque/approximate gaps. The parent
pins its candidate head to `924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2`; no schema
file/source was retrieved here, and live-success claims were not verified by this
worker. Similar derivation makes it a secondary cross-check, not independent
official specification or a rights grant.

The intention/selector/frame statements are unverified reference candidates only.
No release profile is activated. A next narrow original handshake/status milestone
needs permitted bounded field-level schema references and separately reviewed
provenance plus malformed/boundary/sequencing policies before enabling that slice;
historical agreement alone is insufficient. Any runtime exchange remains separately
authorized. Authentication/configuration/play/worldgen remain outside that milestone.

## M11 parent-provided bounded packet field excerpts

On 2026-10-11 the parent supplied a bounded cross-check from pinned mj41
`bb8bb65f2eb6b959ee5661c8925eef11a67e2104` packet-schema/packet-table files and
DallasCarraher `924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2` protocol schema.
Full files were not fetched by this worker. Parent-reported candidate facts:
handshake serverbound ID 0 contains VarInt protocolVersion, hostname string
max 255, unsigned big-endian u16 port and VarInt intentions 1 STATUS/2 LOGIN/
3 TRANSFER (latter two enter login). Status serverbound ID 0 is empty;
clientbound ID 0 JSON string states max 32767; ping/pong ID 1 in their respective
directions each carry signed big-endian i64 time. Secondary agrees with layouts
but omits caps/enum and includes legacy 0xfe absent from the modern packet table.

These are permitted limited reference candidates, not imported data or official
conformance evidence. Echo semantics and timestamp units do not follow from
layout. String measurement/framing provenance was pending at this field-excerpt
stage; the final parent encoding excerpt is recorded below. No byte multiplier
was inferred. The narrow original adapter may reject
login/transfer/legacy explicitly while preserving target resolution failure;
strict protocol/order/echo behavior must remain labeled authored policy.

Parent's final bounded encoding excerpt identifies nonnegative VarInt string byte
length, byte count <=3*maximum and Java String.length UTF-16 units <=maximum:
hostname 255 units/765 bytes; JSON 32767 units/98301 bytes. It identifies unsigned
u16 and signed i64 as big-endian. Signed32 VarInt uses up to five seven-bit groups,
least group first, continuation high bit, two's complement without ZigZag.
Uncompressed outer length uses one to three bytes and body 1..2097151, counting
ID/payload but excluding itself; fragmentation/coalescing are possible. These
limits are pinned-prose-only candidates, not independently corroborated by the
secondary generic schema or this worker's runtime. Unrelated stale counts remain
an evidence quality warning. No complete JSON/schema import occurred.

Exact parent-provided locators are [mj41 pinned tree](https://github.com/mj41/mc26-data/tree/bb8bb65f2eb6b959ee5661c8925eef11a67e2104)
with named `packet_schema.json`/`packets.json` (JSON directory URLs not guessed),
the [retrieved pinned prose](https://raw.githubusercontent.com/mj41/mc26-data/bb8bb65f2eb6b959ee5661c8925eef11a67e2104/docs/protocol.md),
and [Dallas pinned data/pc/26.3/protocol.json](https://github.com/DallasCarraher/minecraft-data/blob/924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2/data/pc/26.3/protocol.json).
The last URL is constructed from the parent's exact revision/path and was not
retrieved here. Named bounded excerpts have parent custody, date 2026-10-11;
no dataset permission follows. The opt-in adapter remains a reference candidate,
while generic release resolution stays evidence-blocked.

## M15 parent-provided finite LOGIN layout relay

On 2026-10-11 the parent/world relayed eleven directional LOGIN layouts agreeing
between the same pinned mj41 packet-schema/table references and Dallas protocol
schema identified above. No additional full schema was retrieved by this worker.
The finite ordered-field/cap table is in
[M15_LOGIN_EVIDENCE.md](M15_LOGIN_EVIDENCE.md): serverbound IDs0..4 Hello/Key/
QueryAnswer/Acknowledged/CookieResponse and clientbound IDs0..5 Disconnect/Hello/
Finished/Compression/Query/CookieRequest. Finished includes mandatory session UUID;
field/string/property/cookie caps are mc26 candidate facts absent from the secondary.
Shared derivation and stale/opaque source limitations remain, rather than becoming
official evidence through agreement. The scoped permission is factual reference
for authored bounded codecs, not generated schema/data import or rights clearance.

Parent-provided primitives include Boolean nonzero read/canonical zero-one write,
presence Boolean, UUID sixteen big-endian bytes, nonnegative VarInt array/list
length and unprefixed remaining bytes; Identifier uses string framing with syntax
unvalidated. Array/rest/payload operator caps are original independent admission
policy. Encoding fields is not authentication permission. The separate pure gate
may accept a parsed Hello claim only to AuthenticationBlocked; general/status
login rejection and generic target evidence block remain.

Prose-only crypto/compression/configuration facts and missing RSA/key/challenge/
digest/session/identity/transfer/offline/ordering/switch/resource contracts are
listed separately in M15_LOGIN_EVIDENCE. No crypto, compression, session service,
configuration or play transition is activated. No runtime/capture/service operation,
dependency adoption or implementation source translation occurred here.

M15 final parent handoff, 2026-10-11, reports first-party
[client discovery](https://discovery.minecraftservices.com/minecraft/client)
session.verify/session.join endpoint declarations only. It also reports
[historical Protocol Encryption revision13871](https://c4k3.github.io/wiki.vg/Protocol_Encryption.html)
RSA key/wrapping/AES/SHA1 formatting prose and
[historical Login](https://c4k3.github.io/wiki.vg/Protocol.html#Login) old compression
boundary ordering. This worker did not fetch them or call the service. Their
limited evidence scope and modern unresolved service/identity/crypto/switch
contracts are detailed in M15_LOGIN_EVIDENCE; old UUID-string/direct-play layouts
are not adopted. Parent-reported OracleJava25 BigInteger formatting and RFC8017
section7.2 failure guidance lack exact supplied locators here and are explicitly
unretrieved. No endpoint metadata or historical agreement activates authentication,
credentials, compression, cipher state or gate progression.

## M17 pure provider seam evidence boundary

M17 adds no fetched source or authenticated observation. Its ten default-Unverified
AuthEvidence flags record caller planning assertions about the unresolved modern
contracts listed in [M17_AUTH_CONTRACT.md](M17_AUTH_CONTRACT.md). A Verified flag,
available provider declaration or provider-claimed Verified response is not new
release/security evidence or authorization. Exact request/name/UUID correlation
is original strict policy, not established online identity binding. Endpoint and
historical custody remain the parent-provided2026-10-11 handoff above; no HTTP,
crypto/dependency/provider execution or LoginGate completion is introduced.

## M39 pure configuration payload relay

On2026-10-11 the parent supplied a finite configuration subset from the same
pinned mj41 packet-schema/table and Dallas26.3 protocol references above,
reporting agreement on21CB/10SB IDs across their shared derived provenance.
No complete inventory or generated file/data was imported. Exact supported
ordered fields, disputed types, unsupported component and source-only caps are
recorded in [M39_CONFIGURATION_EVIDENCE.md](M39_CONFIGURATION_EVIDENCE.md).
NineSB/thirteenCB pure payload roles are independently authored; layout agreement
is reference-candidate evidence, not official26.3 conformance. CB02 is explicitly
unsupported, disputedCB13/SB08 and other unsupplied IDs remain unknown. Generic
release resolution, authentication and configuration/play progression stay blocked.
The remaining bounded facts request is M39_CONFIGURATION_FACTS_NEEDED.md.