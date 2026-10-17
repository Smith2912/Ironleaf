# M68 finite level setup relay

Parent supplied finite facts for protocol777 from its private reference pin
70d6596173e53d4191e0b815ccc6f1af45bda098; this worker inspected no game source, archive, JAR or extracted data.
The following packet roles are sent unconditionally during normal join:
difficulty, border, clocks, default spawn, tick state and tick steps. Rain is
conditional. Their presence is a source observation, not a minimal-client proof.

- CB0a: difficulty VarInt enum0..3 then locked boolean. Reference decoding wraps
  enum ordinals; this original codec strictly refuses values outside0..3.
- CB2c: four big-endian f64 values centerX, centerZ, currentSize, targetSize;
  remaining interpolation VarLong in ticks; VarInt absolute maximum, warning
  blocks and warning ticks. Interpolation and warning durations are ticks.
- CB63: dimension identifier, packed signed X26/Z26/Y12 position, then yaw and
  pitch big-endian f32. Factory normalization does not imply wire normalization.
- CB73: big-endian signed i64 overworld gameTime, VarInt map count, then direct
  world_clock registry ID VarInt, signed totalTicks VarLong, partialTicks f32 and
  rate f32 per entry. All initialized clock holders are included. There is no
  pause boolean; paused clocks use rate0. Map iteration establishes no fixed order.
- CB82: tick rate f32 then frozen boolean. CB83: steps VarInt. Packet IDs82/83
  themselves have two-byte VarInt encodings8201/8301.

Parent supplied these ID-plus-payload literals, excluding transport length:

```text
0a 02 00
2c 3ff0000000000000 c000000000000000 4030000000000000 4040000000000000 14 40 05 0f
73 0000000000000001 01 00 ac02 3f000000 3f800000
63 13 6d696e6563726166743a6f766572776f726c64 0000007ffffff040 42b40000 c1f00000
8201 41a00000 00
8301 00
```

Their frame body lengths are03/25/15/25/07/03 hex respectively. The border
literal has center1,-2, current16/target32, lerp20ticks, max64, warning5blocks/
15ticks. Clock has gameTime1, ID0, total300, partial0.5, rate1. Spawn is
minecraft:overworld at1,64,-1 with yaw90/pitch-30. These are finite anchors,
not captured network sessions or defaults for the candidate world.

Parent reference anchors under26.3/src/net/minecraft: game packet classes
ClientboundChangeDifficultyPacket10–12, InitializeBorderPacket21–51,
SetTimePacket14–16, SetDefaultSpawnPositionPacket9–11, TickingStatePacket9–23,
TickingStepPacket9–22; Difficulty14–18, ByteBufCodecs670–682, ByIdMap98;
WorldBorder483–491/539–540/560–565, WorldBorderCommand88–96/141–156;
ClockNetworkState7–9, WorldClock15, ServerClockManager33/39–43/145–153/220–224;
LevelData36–46; ServerTickRateManager122–124. These references record the parent's
relay provenance, not source inspected or copied by this worker.

The original codec uses at most256 payload bytes, fixed storage and four clocks,
canonical integers, strict booleans, qualified ASCII identifiers up to128bytes,
finite scalars, nonnegative sizes/rates/remaining/warnings/steps and unique
direct clock IDs. Signed gameTime/totalTicks retain full i64 range, finite
partialTicks/yaw/pitch are otherwise unnormalized, and negative-zero bits survive.
These are original strict policies, not claims about reference decoder leniency.
