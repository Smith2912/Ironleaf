# M15 bounded login evidence custody

## Scope and provenance

On 2026-10-11 the parent authorized finite login layout references and original
bounded codecs, not full schema/data/implementation import, authentication or
runtime. This worker receives bounded facts from the parent/team; it performs
no new schema fetch, decompilation, archive inspection or source translation.
The references are candidates with shared bytecode/data derivation, not an
official independent Java 26.3 protocol specification.

Parent locators are the [mj41 pinned tree](https://github.com/mj41/mc26-data/tree/bb8bb65f2eb6b959ee5661c8925eef11a67e2104)
with named `packet_schema.json` and `packets.json` (no guessed directory URLs),
and [Dallas pinned protocol schema](https://github.com/DallasCarraher/minecraft-data/blob/924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2/data/pc/26.3/protocol.json).
Neither full schema was retrieved by this worker. The parent reports eleven
login layouts agreeing between these pins, with mc26 caps absent from the
secondary. See [PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md) for prior
retrieval history, stale prose counts, derivation exposure and rights limitations.
Public visibility/repository MIT does not grant underlying generated content
rights or authorize a dataset import.

## Finite field evidence

The parent/world bounded relay received 2026-10-11 supplies the following LOGIN
layouts. Directions and IDs are state-specific. Limits below are UTF-16 units
with three-times-byte UTF-8 bounds where applicable; caps are reported by the
mj41 candidate, absent from the secondary. These are relayed reference facts,
not worker-retrieved full schema or tested acceptance.

| Direction / ID / role | Ordered payload fields |
| --- | --- |
| Serverbound 0 Hello | String(16) name; UUID profile identity |
| Serverbound 1 Key | ByteArray key bytes; ByteArray encrypted challenge |
| Serverbound 2 QueryAnswer | VarInt transactionId; Optional(RestBytes) payload |
| Serverbound 3 Acknowledged | Empty |
| Serverbound 4 CookieResponse | Identifier key; Optional(ByteArray, maximum 5120 bytes) payload |
| Clientbound 0 Disconnect | JSON String(262144) reason |
| Clientbound 1 Hello | String(20) serverId; ByteArray publicKey; ByteArray challenge; Boolean shouldAuthenticate |
| Clientbound 2 Finished | UUID profileId; String(32767) profileName; property List(maximum 16); mandatory UUID sessionId |
| Clientbound 3 Compression | VarInt threshold |
| Clientbound 4 Query | VarInt transactionId; Identifier identifier; RestBytes payload |
| Clientbound 5 CookieRequest | Identifier key |

Each Finished property contains String(64) name, String(32767) value and optional
String(1024) signature in that order. The mandatory sessionId is not made optional
by historical login layouts. Optional fields have Boolean presence; RestBytes is
unprefixed remaining payload. ByteArray and list lengths use nonnegative VarInt.
UUID byte order is the big-endian most-significant 64 bits followed by the
big-endian least-significant 64 bits. No alternate Key-response branch is supplied.
Identifier has String(32767) framing; namespace/path syntax is not established or
validated by this candidate codec. Exact field names are labels from the bounded
relay, not a complete semantic or identity-verification contract.

Original LoginLimits bound payload bytes to 1..i32::MAX and separately bound
arrays/rest bytes at or below payload cap, allowing zero array/rest caps. Cookie
byte fields additionally use the lesser of the operator array cap and reference
5120 cap. Key/challenge fields have no guessed cryptographic length. Whole-payload
caps can be stricter than reference field maxima; they are operator admission
policy. Parsing nonzero Boolean as true and encoding canonical zero/one are
explicit separate behaviors, without claiming byte-lossless reencoding.

## Primitive candidates and original policy

Parent-provided candidates reuse UTF-8 strings with nonnegative VarInt byte
length and independent UTF-16 unit/three-times-byte bounds; UUID is sixteen
big-endian bytes. Arrays use nonnegative lengths. Boolean reads use nonzero as
true, while authored encoding emits canonical zero/one. Identifier syntax needs
separate original validation and cannot be inferred from string framing.
Exact codec caps and malformed/full-consumption rules must be labeled independently
authored policy wherever evidence does not establish release acceptance.

## Deliberately unresolved transitions and security

The parent's prose-only AES description is 128-bit CFB8 continuous state per
direction, with a sixteen-byte shared secret serving as key and IV. This is not
an implementation instruction or complete security contract. RSA padding, key
encoding, challenge policy, digest/session verification, identity binding,
transfer/offline modes and ordering remain unresolved. No crypto dependency,
secret generation, service access or authentication bypass is authorized.
The unrelated PUBLIC_KEY512 cap must not be reused for login fields.

Compression prose describes outer/DataLength VarInts, zero raw versus positive
zlib data, threshold measurement over packet ID plus fields, nonnegative enable
and negative disable, and a weaker-prose inflated 8388608 bound. Negotiation,
flush/switch boundary and full failure/resource policy remain unresolved; codecs
must not activate compression. Empty configuration-finish ID3 in both directions
does not establish prerequisites/order; configuration remains absent.

The separate pure LoginGate may accept a validated Hello identity only to reach
AuthenticationBlocked. No method may mark authentication complete. Finished
packet encoding is a format facility, not permission to finish login. General
and status candidate sessions retain explicit UnsupportedLogin; full target
resolution and login/configuration/play support remain disabled. No runtime or
client/server compatibility observation is performed.

## Final parent authentication metadata/historical handoff

Before publication the parent supplied bounded metadata/prose findings dated
2026-10-11. This worker did not fetch these pages or call authentication endpoints.
The first-party [client discovery metadata](https://discovery.minecraftservices.com/minecraft/client)
report declares `session.verify` as
`https://sessionserver.mojang.com/session/minecraft/hasJoined` and `session.join`
as `https://sessionserver.mojang.com/session/minecraft/join`. This establishes
reported endpoint discovery only, not methods, request/response schemas, error
behavior, identity binding, credentials or permission to use them.

The parent reports [historical Protocol Encryption](https://c4k3.github.io/wiki.vg/Protocol_Encryption.html)
revision 13871 describing DER X.509 SubjectPublicKeyInfo, RSAES-PKCS1-v1_5
wrapping of secret/challenge, random sixteen-byte shared secret, continuous
AES128-CFB8 with secret as key/IV per direction including frame prefixes, and
SHA1 over serverId ASCII, secret, then exact encoded public key. It describes
signed two's-complement hexadecimal digest formatting. This is historical format
prose, not independently retrieved modern release evidence; no implementation
translation, cryptographic operation or code import follows.

Parent-reported Java25 BigInteger prose supports lowercase magnitude with a minus
sign for negative values, no fixed width/0x, and zero as `0`. The exact Oracle URL
was not supplied/retrieved here; do not invent a locator. General numeric formatting
does not prove Minecraft's current digest inputs or choice of signed conversion.
Parent-reported RFC8017 section7.2 highlights oracle-resistant PKCS1-v1_5 failure
handling; its exact URL was not supplied/retrieved here. A crypto library's presence
alone would not establish safe protocol composition or current RSA parameters.

[Historical Login](https://c4k3.github.io/wiki.vg/Protocol.html#Login) is explicitly
1.12.2/protocol340: parent reports compression before success, with the negotiation
packet in old framing and subsequent packets in new framing. Historical UUID
string/direct-to-play details are obsolete evidence and not adopted. Historical
and current-prose agreement partially corroborates a design requirement only.
Modern RSA/challenge rules, service schemas/errors/profile binding, transfer,
shouldAuthenticate=false policy and exact partial-write cipher/compression switch
remain unknown. Gate behavior is unchanged and no online/offline authentication,
credential, crypto dependency, compression or service call is enabled.
