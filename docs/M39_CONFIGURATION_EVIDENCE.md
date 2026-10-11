# M39 configuration evidence custody

Initially on 2026-10-11 no configuration packet layouts had been relayed. The
parent subsequently supplied the finite subset below, reporting agreement on
IDs/layouts between both existing pinned derived references. This worker did not
fetch either full file or any implementation/data. Requested roles in
M39_CONFIGURATION_FACTS_NEEDED beyond this subset remain requests, not inventory.

The existing M15 bounded parent handoff establishes reference-candidate shared
primitives: signed VarInt, UTF-8 strings bounded by bytes and UTF-16 units,
nonnegative list counts, big-endian signed integers and Boolean presence. It does
not itself establish configuration IDs, NBT fields, identifier grammar or transitions.
Historical finish prose cannot supply modern configuration prerequisites.

Known source custody remains the parent's scoped derived references:
[mj41 pinned tree](https://github.com/mj41/mc26-data/tree/bb8bb65f2eb6b959ee5661c8925eef11a67e2104)
and named packet-schema/table files,
[pinned encoding prose](https://raw.githubusercontent.com/mj41/mc26-data/bb8bb65f2eb6b959ee5661c8925eef11a67e2104/docs/protocol.md),
and [Dallas pinned schema](https://github.com/DallasCarraher/minecraft-data/blob/924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2/data/pc/26.3/protocol.json).
These links identify previous parent custody; this worker has not retrieved them
for M39. Agreement between derived sources does not prove modern conformance.
Generic target resolution and login authentication remain fail-closed.

## Parent-provided ordered subset, 2026-10-11

IDs below use hexadecimal notation. The parent reports both references agree on
these IDs/ordered layouts; string, cookie, enum and count caps are mc26 candidate
facts or prior encoding prose, not independently established by secondary generic
types. Width/sign/endian and optionals are explicit, without inferred sequencing.

| Direction / ID | Ordered payload fields |
| --- | --- |
| SB 00 client information | String16 language; signed i8 view distance; VarInt chat visibility 0/1/2; Boolean chat colors; u8 model customization; VarInt main hand 0/1; Boolean text filtering; Boolean allows listing; VarInt particles 0/1/2 |
| SB 01 cookie response | Identifier key; Boolean presence; optional nonnegative VarInt byte length and bytes <=5120 |
| SB 02 custom payload | Identifier; unprefixed remaining bytes |
| SB 03 finish acknowledgement | Empty |
| SB 04 keepalive | Signed i64 big-endian |
| SB 05 pong | Signed i32 big-endian |
| SB 06 resource-pack result | UUID16 big-endian bytes; VarInt status 0 loaded / 1 declined / 2 failed download / 3 accepted / 4 downloaded / 5 invalid URL / 6 failed reload / 7 discarded |
| SB 07 known packs | Nonnegative VarInt count <=64; namespace/id/version tuple, each String32767 |
| SB 09 accept conduct | Empty |
| CB 00 cookie request | Identifier key |
| CB 01 custom payload | Identifier; unprefixed remaining bytes |
| CB 02 disconnect | Component-shaped unnamed network NBT; codec explicitly UnsupportedComponent, no JSON substitute |
| CB 03 finish | Empty |
| CB 04 keepalive | Signed i64 big-endian |
| CB 05 ping | Signed i32 big-endian |
| CB 06 reset chat | Empty |
| CB 0a post effects | Nonnegative VarInt count; Identifiers |
| CB 0b store cookie | Identifier key; nonnegative VarInt byte length and bytes <=5120 |
| CB 0c transfer | String32767 host; signed VarInt port (endpoint/domain/trust rules unspecified) |
| CB 0d enabled features | Nonnegative VarInt count; Identifiers |
| CB 0f known packs | Nonnegative VarInt count; namespace/id/version tuple, each String32767; candidate CB count cap unspecified |
| CB 12 clear dialog | Empty |
| CB 14 conduct | String32767 |

Identifier uses String32767 framing; its syntax remains separate and unvalidated.
Strings use nonnegative VarInt UTF-8 byte length, <=3 times stated UTF-16 unit
maximum, with the independent unit check. Boolean decode treats nonzero as true;
encoding writes canonical zero/one. No alternate optional-field branch is adopted.

CB13 show-dialog is excluded because registry-holder/direct component semantics
are disputed; SB08 custom-click action is excluded because length-prefixed NBT
versus Boolean-optional rules are disputed. Unsupplied registry data, update-tags
and resource-pack request bodies remain unsupported. The parent reports 21 CB/10
SB table entries, but a table count supplies no missing payload or order facts.

Codec policy adds original independent payload/rest/cookie/list operator caps,
hard256 identifier descriptors and hard64 pack descriptors in both directions;
the latter is original policy for CB where the reference gives no count cap.
Known-pack matching/subsets, transitions/bootstrap prerequisites, omission,
deadlines, consent, resource fetching, cookie trust, transfer trust and conduct
semantics remain unproved. No component/NBT, registry content, negotiation,
authentication gate progression or network handler is enabled.
