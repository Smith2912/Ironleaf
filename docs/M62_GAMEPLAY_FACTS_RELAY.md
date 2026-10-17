# M62 finite gameplay facts, parent relay2026-10-11

The separate researcher interpreted private reference commit
70d6596173e53d4191e0b815ccc6f1af45bda098, Java26.3/protocol777. These are finite
behavior-level decompiler interpretations, not runtime acceptance or independent
official specifications. This writer receives facts only and does not read/copy
reference bodies or import registry datasets. Prior exposure remains documented;
research separation is not a formal legal clean-room guarantee.

All IDs below are hexadecimal Play IDs; payload excludes ID/framing. Fixed
numbers are big-endian. Explicit original canonical/finite/collection policies
must be labeled separately from these relayed facts.

| Direction/ID | Ordered payload |
| --- | --- |
| SB1e position | XYZ Float64; flags UInt8 |
| SB1f position+rotation | XYZ Float64; yaw/pitch Float32; flags UInt8 |
| SB20 rotation | yaw/pitch Float32; flags UInt8 |
| SB21 status | flags UInt8 |
| SB29 action | action VarInt; packed position Int64; face UInt8; sequence VarInt |
| SB42 use-item-on | hand VarInt; packed position Int64; face VarInt; relative-hit XYZ Float32; inside Boolean; world-border-hit Boolean; sequence VarInt |
| SB36 selected slot | signed Int16 hotbar index |
| CB04 acknowledgement | sequence VarInt |
| CB08 block update | packed position Int64; global block-state ID VarInt |
| CB12 container content | container VarInt; state VarInt; stack-list count VarInt; optional stacks; carried optional stack |
| CB14 container slot | container VarInt; state VarInt; signed big-endian Int16 menu slot; optional stack |
| CB6b selected index | index VarInt |

Movement flags: bit0 on-ground, bit1 horizontal collision; canonical0..3. Missing
position/rotation fields retain prior values. No movement-authority or physics
rule follows from those flags.

Action values:0 START,1 CHANGE_DIRECTION,2 ABORT,3 STOP,4 drop-all,5 drop-one,
6 release-use,7 swap-offhand,8 stab. Faces0..5 are down/up/north/south/west/east.
Do not transplant older breaking enums. Hand0 main/1 offhand. Use-item-on contains
no slot field: main hand uses selected hotbar index0..8.

Packed position contains signed X26/Z26/Y12 bits. Signed widths do not by
themselves establish which bit offsets apply; request the exact shift/mask order
before implementing packed-position encode/decode if not separately established.

Ack retains maximum nonnegative sequence and sends on listener tick. It is not
proof of successful placement or debit. The examined valid use-on branch sends
hit-block then adjacent-block corrections before deferred ack. Universal inventory
ordering is unproved. Stale sequence refusal is an explicit original host policy,
not inferred reference behavior.

Container0 has46 menu slots. Hotbar36..44 corresponds selected0..8. Empty optional
stack is00. Nonempty is count VarInt, raw item-ID VarInt, added/removed component
counts, additions with typed values then removed IDs. Empty patch00 00 preserves
defaults. Candidate initial snapshot is46 slots, empty cursor, then CB6b selected
index. A subsequent parent relay resolves CB14's complete order as in the table.
Component value schemas and default values remain unqualified. Support empty
patches only; do not fabricate typed component values.

The same private pin separately resolves stone raw item ID1 and global block-state
ID1. These independently resolved values qualify one source-derived bounded starter
block/item candidate, not runtime acceptance or a complete registry. Other actual
item mappings remain closed. Internal fictional mappings in original fixtures are
not reference datasets.

The same follow-up resolves previous game mode as optional ID+1: absent00,
survival01, creative02, adventure03, spectator04. This establishes that field's
mapping, not the full JoinGame packet or initial-spawn contract. The researcher's
complete19 synthetic frames and spawn/chunk follow-up subsequently arrived and are
recorded in [the finite spawn/chunk relay](M62_SPAWN_CHUNK_FACTS_RELAY.md). They also
qualify air global state0. General packed-coordinate offsets and CB49 relative-flag
meanings remain absent; a single packed example cannot establish them.

Provenance locators, retained by the researcher under
reference/26.3/src/net/minecraft/: ServerboundMovePlayerPacket.java10..42/108..223;
ServerboundPlayerActionPacket.java29..40/68..70; BlockHitResult.java10..35;
Inventory.java55..76; ServerGamePacketListenerImpl.java308..312/1509..1731;
ClientboundContainerSetContentPacket.java13; InventoryMenu.java19..59;
ItemStack.java143..165. These are locators, not source inputs to Ironleaf.

The supplied vectors are original synthetic evidence, not runtime captures. No native
operation, live authentication, reference/server launch or deployment is implied.
