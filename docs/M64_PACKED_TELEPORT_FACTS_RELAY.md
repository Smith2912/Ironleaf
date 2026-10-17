# M64 packed position and teleport facts

Historical implementation status below. [M65](M65_HOST_ASSEMBLY.md) subsequently
implements these finite teleport facts and trusted pending/action integration.

Parent source-fact relay from immutable private reference
70d6596173e53d4191e0b815ccc6f1af45bda098, version26.3/protocol777. No reference
bodies, artifacts or runtime capture are imported. The independently constructed
vectors establish scalar/layout expectations, not client acknowledgment behavior.

## Implemented checked position representation

Packed signed BEi64 has X bits38..63, Z12..37, Y0..11. Independent signed widths
26/26/12 give horizontal range -33554432..33554431 and vertical -2048..2047.
Original pack rejects excess values instead of copying reference masking; unpack
sign-extends each field. These are representation bounds, not dimension/reach or
world-border authority. Existing gameplay routes still refuse coordinate actions.

Finite relayed `(X,Y,Z)` -> eight-byte hex anchors:

| Position | Bytes |
| --- | --- |
| 1,0,0 | 0000004000000000 |
| 0,1,0 | 0000000000000001 |
| 0,0,1 | 0000000000001000 |
| -1,0,0 | ffffffc000000000 |
| 0,-1,0 | 0000000000000fff |
| 0,0,-1 | 0000003ffffff000 |
| -1,-1,-1 | ffffffffffffffff |
| -33554432,-2048,-33554432 | 8000002000000800 |
| 33554431,2047,33554431 | 7fffffdffffff7ff |
| 12345,-64,-23456 | 000c0e7ffa460fc0 |
| 1,64,2 | 0000004000002040 |

Four original bodies check these anchors, independent sign bits, all125 finite
extreme combinations/arbitrary raw bits and adjacent overflowing values.

## Resolved teleport facts, adapter still pending

CB49 payload: teleport ID VarInt, XYZf64, deltaXYZf64, yaw/pitchf32, BEi32 flags.
Bits1/2/4 add source X/Y/Z;8/16 add yaw/pitch;32/64/128 add source deltaX/Y/Z;
256 rotates source delta before component additions. Unset values are absolute.
Result pitch clamps -90..90; yaw does not wrap. Reference ignores unknown flags;
a future original adapter may reject them as strict policy.

Rotate source delta about X by source pitch minus resulting pitch, then Y by
source yaw minus resulting yaw. Only selected delta flags preserve the resulting
components. Rotate alone therefore does not preserve source movement. Anchors:
yaw350 plus30 with8 becomes380; pitch80 plus20 with16 clamps90; source delta0,1,0
and source yaw/pitch0,0, packet yaw/pitch90,90 with0x1e0 becomes approximately
-1,0,0; mask0x100 with packet delta4,5,6 retains exactly4,5,6.

Mixed0x065 source position100,64,-300/delta2,3,4 and packet position1.25,2.5,-3.75,
delta0.5,-0.25,1/yaw15/pitch-20 produces101.25,2.5,-303.75/delta2.5,2.75,1.
Teleport300 yields62 CB49 payload bytes (without ID/frame):

```text
ac02
3ff4000000000000 4004000000000000 c00e000000000000
3fe0000000000000 bfd0000000000000 3ff0000000000000
41700000 c1a00000 00000065
```

SB00 has ID VarInt, absolute XYZf64, yaw/pitchf32; no flags/delta. The mixed
example's34-byte payload is:

```text
ac02
4059500000000000 4004000000000000 c072fc0000000000
41700000 c1a00000
```

Reference ignores nonmatching IDs; matching ID requires pending position and valid
numbers, restores pending authority/clears custody, then passes acknowledgment
coordinates through ordinary movement validation. Matching ID alone never grants
client-coordinate authority. Original pending custody/movement integration is
still required; this milestone does not add a teleport consumer.

Fact anchors at the private pin under reference/26.3/src/net/minecraft:
core/BlockPos.java49; network/FriendlyByteBuf.java319;
network/protocol/game/ClientboundPlayerPositionPacket.java12;
world/entity/PositionMoveRotation.java13/30; world/entity/Relative.java13;
world/phys/Vec3.java238; network/protocol/game/GameProtocols.java63;
network/protocol/game/ServerboundAcceptTeleportationPacket.java9;
server/network/ServerGamePacketListenerImpl.java558/1256. These are provenance
locators, not dependencies or newly inspected reference bodies in this writer.
