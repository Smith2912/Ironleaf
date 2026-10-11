# M65 enclosing Join facts

Parent supplied finite source interpretation at private reference pin
70d6596173e53d4191e0b815ccc6f1af45bda098, Java26.3/protocol777. No reference
implementation, JAR, asset, registry dataset or runtime observation was imported.

CB32 is playerId signed BEi32, hardcore boolean, counted dimension identifier
strings, maxPlayers/chunkRadius/simulationDistance VarInts, reducedDebugInfo,
showDeathScreen and doLimitedCrafting booleans, CommonSpawnInfo, onlineMode and
secureChat booleans. CommonSpawnInfo has no extra envelope: dimension-type raw
holder VarInt (no +1), dimension key string, seed BEi64, current game mode VarInt,
previous mode offset (0 absent,1..4 mode+1), debug and flat booleans, optional
GlobalPos, portal cooldown VarInt and signed sea-level VarInt (no ZigZag).
Optional GlobalPos is presence boolean, independent dimension key string and
packed signed BEi64. Coordinate construction uses the existing checked packer.

Independent fictional vector A, payload38 bytes:

```text
00000001 00 0103783a61 140806 000100 00 03783a61
0000000000000000 0104 0001 00 003f 0100
```

Dimension x:a, player1, max20/radii8/6, creative/current1, spectator/previous3,
flat true, no death position, cooldown0, sea level63, online true, secure false.
Body39 including packet ID32 has frame prefix2732. Vector B replaces absent
death00 with0103783a61ffffffc000002fc0 (x:a, X-1/Y-64/Z2): payload50, body51,
frame prefix3332. These vectors establish serialization, not client acceptance.

Source collection semantics collapse duplicates and do not prescribe iteration
order. Generic collection maximum is i32, not its65536 initial allocation cap.
Generic string UTF16 bound32767 and numeric fallback behavior are broader than
this original strict codec: payload<=1024,1..4 unique dimensions, ASCII-qualified
identifiers<=128 bytes, player>=0, maxPlayers1..64, radii0..32, modes0..3,
nonnegative holder/cooldown and full signed sea-level range. Canonical VarInts,
booleans and full consumption are required. Decode borrows input with a fixed
four-entry dimension array; encoding validates fields and size before allocation.

Provenance locators under reference/26.3/src/net/minecraft at that pin:
ClientboundLoginPacket14–16, CommonPlayerSpawnInfo15–17, GlobalPos18,
ByteBufCodecs441–456/459–511/694–722, BlockPos49–84/103–114,
FriendlyByteBuf323–334, GameType20–30, ResourceKey26–30, Utf8String13–59,
GameProtocols67–68, ProtocolInfoBuilder41–47, IdDispatchCodec90–113.
Locators identify parent facts; this writer did not inspect reference bodies.
