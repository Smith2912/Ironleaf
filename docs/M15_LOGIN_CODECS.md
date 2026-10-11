# Bounded pure login payload codecs

login.rs implements independently authored borrowed payload codecs for eleven
parent-supplied Java26.3 login roles. These facts are derived from the parent's
pinned bounded crosscheck, not independently fetched official prose or bytecode
review by this team. No implementation, captured traffic, game data or crypto code
was imported. Codecs neither frame packets nor perform networking, authentication,
encryption, compression, signature verification, registry configuration or gameplay.
The status candidate and broad fail-closed target resolver remain separate.

## Exact payload surface

decode_serverbound(id, payload, LoginLimits) and decode_clientbound return borrowed
ServerboundLogin and ClientboundLogin values. encode_serverbound(&packet, limits) and
encode_clientbound return Vec<u8> containing only the payload: no packet ID, outer
length prefix or direction discriminator. packet.id() returns the corresponding
direction-specific ID for a caller to use separately. Equal IDs in opposite directions
do not imply equal layouts. Every decoder requires exact payload exhaustion.

| Direction/ID | Variant | Ordered fields and supplied caps |
| --- | --- | --- |
| Serverbound0 | Hello | name String16, profile_id UUID |
| Serverbound1 | Key | key_bytes ByteArray, encrypted_challenge ByteArray |
| Serverbound2 | QueryAnswer | transaction_id signed VarInt, presence Boolean, optional unprefixed RestBytes payload |
| Serverbound3 | Acknowledged | Empty |
| Serverbound4 | CookieResponse | key Identifier String32767, presence Boolean, optional ByteArray payload max5120 |
| Clientbound0 | Disconnect | reason JSON String262144 |
| Clientbound1 | Hello | server_id String20, public_key ByteArray, challenge ByteArray, should_authenticate Boolean |
| Clientbound2 | Finished | profile_id UUID, name String32767, counted properties max16, mandatory session_id UUID |
| Clientbound3 | Compression | threshold signed VarInt |
| Clientbound4 | Query | transaction_id signed VarInt, identifier String32767, unprefixed RestBytes payload |
| Clientbound5 | CookieRequest | key Identifier String32767 |

UUID fields preserve the sixteen ordered bytes corresponding to the supplied
big-endian UUID representation, with no numeric normalization, identity verification,
formatting or allocation. ByteArray uses a nonnegative VarInt byte count; negative
counts reject. RestBytes consumes all remaining payload with no extra prefix.
Boolean decodes zero as false and every nonzero byte as true; writers emit canonical
0/1. Optional fields use this Boolean presence prefix. Absent QueryAnswer data must
leave no trailing bytes; present empty rest and absent rest remain distinct values.
Signed transaction IDs/compression thresholds preserve i32 values without semantic
range restrictions. A decoded Compression packet does not enable compression.

Property contains borrowed name String64, value String32767 and optional signature
String1024. Properties privately stores [Option<Property>;16] and a length, preserving
physical order/duplicate names. from_slice checks only the fixed count and copies
borrowed descriptors, not text. len/is_empty/get(index) and iter expose readonly copied
descriptors. Text validation occurs in decoding/encoding; constructing Properties alone
does not validate strings or signatures. No maps, text ownership, deduplication or
texture/profile semantics are introduced. Finished's session UUID is mandatory even
when properties are empty; missing bytes are a truncation error, never a default UUID.

ClientboundLogin has a narrowly scoped clippy::large_enum_variant allowance because
Finished deliberately stores at most sixteen property descriptors inline, avoiding
heap allocation/indirection during decode. Lead compile diagnostics on its current
platform reported Finished824 bytes versus Hello49, with enum832 bytes; these are
platform/compiler observations, not portable layout guarantees or serialization sizes.

## String and resource policy

Every supplied String cap counts UTF-16 units, with a UTF-8 byte cap three times that
unit cap. Prefix length counts UTF-8 bytes, using a nonnegative VarInt. Parsing is
strict standard UTF-8 via Reader; supplementary characters count two UTF-16 units.
No normalization or replacement decoding occurs. Exact malformed-UTF8/overflow-VarInt
acceptance against Java remains unverified policy, not established interoperability.
Identifier syntax and JSON syntax are intentionally unvalidated: their fields are
bounded raw &str. A accepted String can therefore contain syntactically invalid
identifier/JSON data. No parser/semantic approval of those contents is implied.

LoginLimits::validate is public: maximum_payload_bytes must be1..=i32::MAX; maximum
array/rest caps may be zero but cannot exceed the payload cap. These are original
codec resource limits, not release frame caps, handshake/status caps or crypto key
lengths. Arrays independently use maximum_array_bytes; cookie payload applies
min(that original cap, supplied5120). Public/encrypted keys and challenges have no
invented512-byte primitive cap or cryptographic length validation. RestBytes uses
maximum_rest_bytes. Empty arrays/rest are valid where their role permits them.

Decoder order is limits validation, complete payload byte cap, ID/layout parsing, then
trailing exhaustion. Unknown direction IDs return UnknownPacketId(i32). InvalidLimits,
PayloadLimit, ArrayLimit, RestLimit, StringLimit, PropertyLimit and TrailingPayload
are distinct; malformed primitives/truncation/negative lengths return Wire(WireError).
Count caps are checked before traversing property entries or reading array bodies.
All strings/arrays/rest borrow payload; only scalar/UUID and fixed property descriptors
are copied. Decoding allocates no heap and has no mutation of caller input or world.

Encoders validate limits and perform a no-allocation count pass over all accepted
fields, using checked aggregate payload size, exact string byte/unit checks, array/
rest caps and canonical scalar/Boolean/length output. A rejecting preflight may stop
at its first error; every successful preflight validates the complete payload before
allocation. Only then is exact counted output reserved fallibly (AllocationCapacity
on reserve failure) and the same immutable fields traversed again to fill it. Fixed
stack VarInt buffers avoid incremental allocations. Acknowledged encodes empty output
without allocating despite a nonzero configured payload cap. No partial Vec escapes
on an error. Allocators may overreserve; configured logical bytes do not give physical
heap, stack or aggregate CPU quotas. Caller repeated use and borrowed data ownership
remain outside these per-call resource limits.

## Debug and fail-closed gate

Packet/Property/Properties Debug is redacted: packets show directional type and numeric
ID only, Properties shows count, Property shows no contents. This avoids accidentally
formatting names, keys, challenge data or property values through these implementations.
It is not secret zeroization or a logging policy for external hosts/callers, which
still own the source text/bytes and can format fields directly. No logging is performed.

The lead-owned LoginGate is a separate pure memory boundary. It validates LoginLimits,
fully decodes a serverbound payload and accepts only Hello in AwaitHello. Successful
Hello exposes a borrowed claimed name/UUID and advances to AuthenticationBlocked;
these fields are not authenticated. There is no transition method to logged-in,
configuration or play. Malformed or valid non-Hello packets leave AwaitHello unchanged;
after blocking all receive calls reject AuthenticationUnavailable without decoding.
Explicit logical close is terminal and performs no transport shutdown or secret cleanup.
World-team read-only review of the gate and its three fixture bodies found no required
correction. The gate is not connected to the status candidate or connection manager.

## Evidence and provenance

World team authored login.rs and this document from the owner's frozen M15 facts/API;
lead owns module wiring, gate and compile validation, simulation independent codec
fixture source, protocol evidence/review docs. This team performed no compilation,
tests, callbacks/runtime, crypto/auth requests, sockets/filesystem fixtures, installs,
fetches, implementation/data imports or deployment. Source/compile consistency does
not establish any live login or client/server compatibility. Authored work is
GPL-3.0-only; prior exposure remains in PROVENANCE.md without a legal clean-room claim.

Simulation read-only codec/gate review found no required correction. World-team
read-only review of eleven independent codec fixture bodies found no required correction:
literal eleven roles, field/UUID order, mandatory session UUID, Boolean normalization,
fixed-layout truncations/trailing bytes, array/cookie and string byte/unit boundaries,
ordered sixteen properties, rest semantics, exact payload preflight and the large
Disconnect cap agree with source. The final independent fixture checks profile names,
identifiers and property values at32767/+1 units, property names at64/+1 and signatures
at1024/+1, including supplementary characters. Authored vectors are not captures or a Java oracle;
this team did not compile or execute them. Lead compile-only diagnostics motivated
the narrowly scoped enum lint allowance described above; no broad lint disable added.
