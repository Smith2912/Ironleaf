# M44 finite play layout relay

Parent supplied these read-only factual observations on2026-10-11 from pinned
[mj41 packet_schema.json](https://github.com/mj41/mc26-data/blob/bb8bb65f2eb6b959ee5661c8925eef11a67e2104/packet_schema.json),
[packets.json](https://github.com/mj41/mc26-data/blob/bb8bb65f2eb6b959ee5661c8925eef11a67e2104/packets.json),
[manual protocol document](https://github.com/mj41/mc26-data/blob/bb8bb65f2eb6b959ee5661c8925eef11a67e2104/docs/protocol.md)
and [Dallas protocol.json](https://github.com/DallasCarraher/minecraft-data/blob/924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2/data/pc/26.3/protocol.json).
This executor receives finite facts, without fetching/importing those files,
implementation code, game archives or actual registry data. Shared derived
provenance limits independence; agreement is a reference candidate, not official
compatibility evidence or legal clean-room status.

Both schemas agree on these hexadecimal packet IDs and ordered fields. Fixed
scalars are big-endian; variable counts/lengths use VarInt. Semantic constraints
on teleport/type IDs, flags and float correction mathematics are unproved.

| Role | ID | Ordered fields |
| --- | --- | --- |
| Clientbound keepalive |2d| signed64-bit ID |
| Serverbound keepalive |1c| signed64-bit ID |
| Clientbound player position |49| VarInt teleport ID; f64 x/y/z; f64 dx/dy/dz; f32 yaw/pitch;32-bit flags |
| Serverbound teleport acceptance |00| VarInt teleport ID; f64 x/y/z; f32 yaw/pitch |
| Clientbound chunk with light |2e| i32 chunk X/Z; heightmaps; length-delimited opaque sections; block entities; four masks; sky updates; block updates |

Heightmaps: VarInt entry count; each entry VarInt enum then VarInt word count
and signed64-bit words. Enums0..5 respectively WORLD_SURFACE_WG, WORLD_SURFACE,
OCEAN_FLOOR_WG, OCEAN_FLOOR, MOTION_BLOCKING, MOTION_BLOCKING_NO_LEAVES.

Sections: VarInt byte length then opaque bytes. Block entities: VarInt count;
each packed XZ byte, i16 Y, VarInt type registry ID, optional compound unnamed
network NBT. TAG_End byte0 means absence, rather than a Boolean prefix; present
roots begin TAG_Compound10. Compound structure is not evidence of valid entity
data or actual registry association.

Masks are four VarInt-length byte arrays, in sky, block, empty sky, empty block
order. They are not relayed as counted u64 lists. Sky/block update lists each use
VarInt entry count, then VarInt byte length plus bytes per entry. Source A bounds
each array to at most2048 bytes; exact required length is unproved. Mask semantics,
section Y correspondence, heightmap packing and bootstrap order remain gated.
Only an original bounded outer codec accepting explicit values/opaque sections
is supported by this relay.

Section serialization is only a manually documented candidate in source A;
extracted nodes are partial/opaque and source B leaves section bytes opaque.
Manual claims: two i16 counts per section, non-empty blocks and fluids; block
and biome palettes; no section-count prefix; no packed-long-count prefix; count
derived from entry count/width; low-to-high values within big-endian words with
no cross-word entry. Width0 has one VarInt ID and no words. Block selectors1..4
use effective4bits,5..8 match width; biomes1..3 match width. Global widths derive
from registries, not hardcoded examples. Spatial/section order and count meaning
are unestablished. This does not authorize a client-compatible section encoder.
M43's independently chosen container remains a separate contract.

Join-game32 remains blocked on previous mode: the schema relay conflicts
OPTIONAL_VAR_INT(0absent/value+1) vs u8. Subsequent authored prose from
[BungeeCord PR4033](https://github.com/SpigotMC/BungeeCord/pull/4033) explicitly
states current mode changed from byte to VarInt for26.3, corroborating source A
and showing source B's current-mode shape is stale.
[NeoForged26.3 primer](https://docs.neoforged.net/primer/docs/26.3/) states previous
mode became Optional and OPTIONAL_STREAM_CODEC was added. Neither prose source
establishes the previous-mode zero/ID-plus-one sentinel. Parent did not open the
linked decompiled diff or copy implementation code. Dimension
type agrees as plain VarInt registry ID with no offset, but that isolated fact
does not resolve the packet. No disputed contract is silently selected.

No actual registry import, join-game, finish/play activation, auth bypass,
runtime test/server/client/oracle or Railway action is authorized by this relay.
