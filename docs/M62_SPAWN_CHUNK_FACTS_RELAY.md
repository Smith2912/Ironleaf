# M62 finite spawn and chunk follow-up

The parent supplied behavior-level interpretations from private reference pin
70d6596173e53d4191e0b815ccc6f1af45bda098, Java26.3/protocol777. This document
records factual inputs and implementation gaps. It is not a reference runtime
result, complete compatible bootstrap or permission to import implementation,
registry resources, artifacts or datasets. The writer does not open the cited
reference bodies. The separate researcher's synthetic frames are original fixtures,
not captured traffic. Existing runtime observations remain separate evidence.

## Spawn fields and synchronization

Current game mode uses VarInt0..3 for survival/creative/adventure/spectator.
Previous mode uses offset VarInt0 absent,1..4 for those modes. It has no separate
presence Boolean. The interpreted decoder falls back to zero for invalid present
IDs; a strict original mode range would be a separate policy.

Common spawn fields, in order: dimension-type holder raw VarInt, dimension resource
key string, seed Int64, current mode VarInt, previous offset VarInt, debug Boolean,
flat Boolean, optional last-death GlobalPos, portal cooldown VarInt, sea level
VarInt. Numeric dimension-type ID and resource key are separate. This does not
supply the enclosing full Login/JoinGame fields or the nested GlobalPos codec.

CB49: teleport VarInt, position XYZ Float64, delta XYZ Float64, yaw/pitch Float32,
relative flags Int32. SB00: teleport VarInt, position XYZ Float64, yaw/pitch Float32.
Relative-flag meanings are still absent; an ID-only acceptance is incomplete.
CB0c batch-start is empty, CB2e chunk/light follows, CB0b batch-finish has size
VarInt. SB0b batch-received has desired chunks/tick Float32; SB2c loaded is empty.
Batch-start alone establishes neither receipt nor loading. CB27 loading event
contains byte13 and Float32 zero.

The stock bootstrap has many additional player/world synchronization packets.
An original candidate can prioritize Login, abilities, position/accept, loading,
cache center/radius, complete chunk batch/ack, inventory and health. No evidence
here establishes that a real client accepts omission of the other packets.

## Negotiated data

Known packs use namespace/id/version tuples, serverbound list cap64, stock core
tuple minecraft/core/26.3. Full ordered equality with the offered list enables
payload omission. Subsets, reordering and empty replies to a nonempty offer disable
all negotiated omission. Registry ID, entry count and ordered entry identifiers
still transmit; each entry has a presence Boolean and NBT if present. An absent
payload relies on matched local client resources, not arbitrary defaults.
Numeric registry IDs follow transmitted order.

Tags follow registry synchronization and map registry/tag names to VarInt ID lists;
static and dynamic registries contribute and empty registry tag maps are omitted.
The listed synchronized registry set has32 families, including biome, dimension,
clock, damage, enchantment and variant dependencies. The13 explicit nonempty
variant/painting validators are only a lower constraint. Client-safe membership,
NBT dependency closure and tag membership remain unknown. Empty registries/tags
are not qualified as universally safe. Default feature is minecraft:vanilla.
Configuration completion/ack follows the join task.

## Candidate mappings and dimension

Independent derivations establish global block-state air0/stone1 and raw item
stone1, with minecraft:stone item/block pairing. AIR then STONE registration into
fresh item and global-state numeric spaces establishes these finite values; other
actual items remain unqualified. One stone with empty patch is01010000. Empty
patch inherits type defaults; no complete typed default dataset is provided.

Biome/dimension IDs follow loaded/transmitted order. Plains is the palette factory
default but its numeric ID/NBT is not established. Stock overworld minY-64 and
height/logicalHeight384 imply24 sections Y-4..19 and26 light sections Y-5..20.
Skylight=true, ceiling=false, coordinate scale1. A different original slab is
possible with consistent declared dimension, spawn and heightmaps; stock flat
bedrock/dirt/grass top-61 and standing-60 are not requirements for that slab.

## Chunk, palette, heightmap and light wire facts

CB2e starts Int32 chunkX/chunkZ, followed by chunk data and light data. Chunk data
contains heightmap map, VarInt section byte length, exact sections, block-entity
count/entries. Examined section byte limit2097152. Serialize all dimension sections
lowest first, including air. Each starts Int16 nonair and Int16 fluid-bearing counts,
then block and biome palettes.

Each palette has UInt8 bits, descriptor and the calculated BE UInt64 words. It
has no word-count VarInt. Singleton bits0 has global-ID VarInt and zero words.
Indirect has entry count/global-ID VarInts; direct has no descriptor. Block4096
index=x+16*z+256*y, indirect bits4..8. Biome64 quart index=x+4*z+16*y, indirect
bits1..3. Entries use low bits first and never cross words: entries/word=floor(64/
bits), words=ceil(cells/(entries/word)).

Heightmaps carry map count, type VarInt, word count VarInt and BE words. Client
types1 WORLD_SURFACE,4 MOTION_BLOCKING,5 MOTION_BLOCKING_NO_LEAVES. Column index
x+16*z; bits=ceil(log2(height+1)); value=first available Y-minY. Height384 uses
bits9/37 words. Heightmaps have a word-count field even though palettes do not.

Light order: sky-present, block-present, sky-empty, block-empty masks, then sky
and block lists. Masks have VarInt byte count and little-index BitSet bytes.
Lists have count; each layer has length VarInt and2048 nibble bytes. Arrays follow
set bits ascending. No trust-edges Boolean. Bit0 is minSectionY-1. Nibble index
x+16*z+256*y; even low nibble/odd high. FF represents uniform light15.

Independent finite examples: one-byte-ID air singleton section8 bytes; stone
singleton1000000000010000 with fictional biome0. Block bits4 has256 words, bits5
342; entry11 uses word0 bits55..59, entry12 starts word1. Biome bits2 has2 words,
bits3 has4. Light bits0/8 encode020101; all26 bits04ffffff03. At minY-64 and highest
solid63, heightmap value128. Palette-index, packing, section-size, light-mask and
popcount/layer checks should be explicit original policies, not asserted universal
stock rejections. Rendering and minimum lighting remain unvalidated.

Read-only comparison of existing original code finds matching projection cell
order and matching outer heightmap/light field structure. SectionPalette is a
logical internal representation, however: it always packs indices with bits1..12,
including uniform values. It needs an explicit wire adapter for singleton0 and
indirect widths; direct serialization would contradict this relay. The existing
outer builder keeps section bytes opaque and does not validate dimension section
order/counts, exact2048 light layers, present/empty mask overlap, dimension mask
bounds or array count/popcount. Original SectionLight covers block light, not
skylight/boundary layers or network nibble custody. These are compatibility gaps
in deliberately incomplete contracts, not a claim of completed chunk output.

## Inventory and incomplete coordinate facts

Menu hotbar0..8 maps36..44, offhand45. Inventory state advances with mask32767;
32767 wraps to0. The raw codec alone does not impose those state/menu bounds or
historical special-container semantics. Optional-stack count<=0 is empty in the
interpreted reference; negative-count refusal is our stricter original policy.
Component additions have typed values without per-component byte-length prefixes.

The19 synthetic frames include supported gameplay/inventory roles plus CB6e and
CB62 examples. Those examples alone do not provide full raw-inventory/cursor schemas.
Their production codecs remain closed. The sample block(1,64,2) packs as
0000004000002040, but a single sample does not establish general axis shifts/masks.
No packing or coordinate action authority is inferred from it.

## Provenance anchors only

All below are within reference/26.3/src/net/minecraft at the private pin above:
CommonPlayerSpawnInfo.java15; GameType.java20; ByteBufCodecs.java120;
PlayerList.java167/712; ClientboundPlayerPositionPacket.java14;
ServerboundAcceptTeleportationPacket.java11; ClientboundGameEventPacket.java26;
PlayerChunkSender.java30/130; ClientboundContainerSetSlotPacket.java24;
ItemStack.java143; DataComponentPatch.java77; Items.java72/1982/2024/2058;
BuiltInRegistries.java361; MappedRegistry.java60/130/220; Blocks.java85/2029;
IdMapper.java28; BlockItemIds.java12; BlockItemId.java19. These cite factual
derivations; they are not source or resource imports.
