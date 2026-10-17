# M67 abilities, cache and health facts

The parent supplied finite facts from private reference pin
70d6596173e53d4191e0b815ccc6f1af45bda098, Java26.3/protocol777. Packet IDs derive
from registration order including the bundle delimiter at ID0. No reference
implementation, JAR, generated dataset or runtime capture was imported or read
in this source task. These are source interpretations and independently authored
literal fixtures, not client acceptance.

| Clientbound ID | Payload fields in order |
| --- | --- |
| 0x41 abilities | flags u8, fly speed f32 BE, walk speed f32 BE |
| 0x60 cache center | signed VarInt chunk X, signed VarInt chunk Z |
| 0x61 cache radius | VarInt radius |
| 0x6a health | health f32 BE, food VarInt, saturation f32 BE |

Abilities bits are invulnerable1, flying2, mayfly4, instabuild8. Relayed defaults
are fly0.05/walk0.1. Creative preserves the flying bit; spectator flags7. Source
decoding ignores high bits and writing emits low4. Its packet codecs do not check
float finiteness/ranges. Original codecs instead reject high flag bits, nonfinite
or negative floats, negative radius/food and noncanonical VarInts. Negative zero
retains its exact bits. Cache coordinates retain all signed i32 values; signed
VarInt is not ZigZag and negative values occupy five bytes. Structural validation
alone supplies no model, world-border, registry or movement authority.

Parent literal anchors include packet ID but exclude length/compression/encryption:

```text
survival abilities:       41 00 3d4ccccd 3dcccccd
creative not flying:      41 0d 3d4ccccd 3dcccccd
spectator:                41 07 3d4ccccd 3dcccccd
cache (0,0):              60 00 00
cache (-1,128):           60 ffffffff0f 8001
radius change to2:        61 02
health20/food20/sat5:      6a 41a00000 14 40a00000
level chunks load start:  27 0d 00000000
batch start:              0c
batch finish one:         0b 01
serverbound rate9:        0b 41100000
serverbound loaded:       2c
```

Join already carries initial view distance. Reference PlayerList does not send
an initial cache-radius packet; 0x61 is sent on configured distance change.
Health is sent from sentinel tracking on a later player tick, with no established
fixed total order relative to initial chunks. It must not be inserted into an
invented reference initial ordering.

Observed reference placement order is Join, difficulty, abilities, held slot,
recipes, applicable permission/recipe-book/scoreboard, join announcement, initial
teleport, optional status, existing-player information, newcomer registration/
broadcast, level information, player addition, applicable effects/inventory and
flushing resume. Level information contains world border, clocks, default spawn,
optional rain, loading event13/f32 zero and tick-rate update. This observed order
does not prove every packet is required or any omitted packet is safe to omit.
Cache center precedes marking chunks pending for the new view. Batch start
precedes its chunk frames and batch finish carries the count.

Reference unloaded state initially has a60-player-tick timeout fallback. Empty
SB2c clears it; this is not proof terrain rendered. Movement/digging/item paths
gate on loaded state; movement also waits for a matching teleport, and item-on
requires none pending. Original actions preserve independent authoritative model
validation, never treating acknowledgment coordinates as authoritative.
Reference batch rate initially9, with one unacknowledged batch, expanding to10
after acknowledgment. Requested rate clamps0.01..64 and NaN becomes0.01. The
original one-batch candidate retains stricter finite positive<=64 and one-receipt
policies, and requires an explicit Loaded receipt without timeout fallback.

Provenance anchors below are under reference/26.3/src/net/minecraft at that pin:
network/protocol/game/ClientboundPlayerAbilitiesPacket.java12–15/32–64,
ClientboundSetChunkCacheCenterPacket.java19–26,
ClientboundSetChunkCacheRadiusPacket.java17–22, ClientboundSetHealthPacket.java21–30;
server/players/PlayerList.java158–206/712–725/888–900;
server/network/ServerConfigurationPacketListenerImpl.java104–108/166–186;
server/level/ChunkMap.java1139–1151/1227–1253;
server/network/PlayerChunkSender.java30–39/56–81/130–141;
ServerGamePacketListenerImpl.java290–295/558–580/1223–1250/1458–1460/
1555–1589/2544–2565. These are parent provenance locators, not inspected bodies
or dependencies in this source task.
