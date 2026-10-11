# M63 selected-entry core-pack profile

The parent supplied a finite candidate profile derived by a separate researcher
from private reference pin70d6596173e53d4191e0b815ccc6f1af45bda098. These are
behavior/identifier facts and selected dependency interpretations, not copied
implementation, bulk datasets or runtime/client acceptance. The writer does not
read reference bodies. This profile defines its own transmitted numeric order;
it does not reproduce stock membership or numeric assignments.

## Finite manifest

All names below are in minecraft. Use the32-family order in the table, including
14 explicitly empty families as a candidate policy. Empty families are not proven
safe for every client consumer. Each listed selected entry is a core-pack candidate;
no custom/overridden entry can gain omission merely by claiming a core pack match.

| Registry in transmitted order | Selected entries in transmitted order |
| --- | --- |
| worldgen/biome | plains |
| chat_type | empty |
| trim_pattern | empty |
| trim_material | empty |
| wolf_variant | pale |
| wolf_sound_variant | classic |
| pig_variant | temperate |
| pig_sound_variant | classic |
| frog_variant | temperate |
| cat_variant | tabby |
| cat_sound_variant | classic |
| cow_sound_variant | classic |
| cow_variant | temperate |
| chicken_sound_variant | classic |
| chicken_variant | temperate |
| zombie_nautilus_variant | temperate |
| painting_variant | kebab |
| sulfur_cube_archetype | empty |
| dimension_type | overworld |
| damage_type | the25 identifiers below |
| banner_pattern | empty |
| enchantment | empty |
| jukebox_song | empty |
| instrument | empty |
| test_environment | empty |
| test_instance | empty |
| dialog | empty |
| world_clock | overworld |
| timeline | day, early_game, moon, villager_schedule |
| decorated_pot_pattern | empty |
| block_transformer | empty |
| worldgen/block_state_provider | empty |

Damage order: in_fire, campfire, lightning_bolt, on_fire, lava, hot_floor, in_wall,
cramming, drown, starve, cactus, fall, ender_pearl, fly_into_wall, out_of_world,
generic, magic, wither, dragon_breath, dry_out, sweet_berry_bush, freeze, stalagmite,
outside_border, generic_kill. These25 are an examined shared Level/DamageSources
initialization constraint, additional to13 explicit nonempty variant/painting
validators. They are not a complete client-only dependency survey.

There are45 entries in18 nonempty families. IDs are each entry's zero-based index
in its transmitted registry: profile dimension overworld0, biome plains0, clock
overworld0; timeline day0/early_game1/moon2/villager_schedule3. These are dynamic
profile assignments, separate from static air/stone state0/1 and stone item1.
Dimension resource key minecraft:overworld remains separate from its holder ID.

## Negotiation and declared dependency closure

Request exactly minecraft/core/26.3 and require the exact ordered echo before
emitting omitted payloads. A mismatch stops this candidate; no reviewed explicit
NBT fallback exists. Every selected entry still transmits registry/entry names,
entry count and payload-present=false. Matched resources supply only those named
entries; omitted members/families are not silently populated from the core pack.
The loader builds fresh registries and uses transmitted order before binding tags.

Overworld dimension references dynamic clock overworld, dynamic timeline tag
in_overworld and static block tag infiniburn_overworld. The four selected timelines
reference overworld clock. The finite dynamic tag bindings are timeline/in_overworld
->[day,early_game,moon,villager_schedule] and timeline/universal->[villager_schedule],
whose IDs must be derived from the manifest rather than unchecked ordinal inputs.
The subsequent relay establishes static registry minecraft:block tag
minecraft:infiniburn_overworld with netherrack raw block ID334 and magma_block raw
block ID729. Its member list is02ce02d905. These are reviewed static block IDs,
not item/global-state IDs or profile-assigned dynamic ordinals. No additional
dynamic RegistryData entries are required for these static holders. The complete
finite plan therefore has two tag groups and three tags.
Missing dynamic holders/tags can fail freeze independently of explicit nonempty
validators. Static registry context and static tags are separate inputs.

Biome's network codec substitutes empty generation settings, so this declared
network profile does not include plains placed-feature/carver generation graphs.
Selected variant network codecs omit server-side spawn conditions; sound variants
use static sound events and painting uses a direct codec. These observations remove
specific declared dynamic edges; they do not prove full consumer closure.

## Candidate scope and acceptance limits

The narrow static membership is now resolved as a source-derived specification.
Dynamic registries bind their tags then freeze. Frozen static registries instead
prepare a tag reload, expose a patched lookup during dynamic decoding, and later
apply the pending memberships. The examined server path stages static tags first,
freezes loaded dynamic registries, then applies static tags. Client handler timing
is absent from this archive. Static reload replaces the active tag map; this finite
definition does not preserve every other local block tag. Datapack overrides need
separate provenance. Outgoing IDs must match reviewed static mappings rather than
relying on the interpreted resolver's filtering of unresolved members.

The examined shared Level constructors need plains and25 damage entries already
selected here. Entity/LivingEntity/Player construction introduces no additional
named dynamic-registry lookup in the inspected paths. Clock initialization iterates
supplied clocks/timelines rather than demanding complete stock lists. This supports
preparing a bounded first owner playtest candidate. It does not prove client-only
initialization or broader tag-dependent behavior. The14 empty-family policy and
unexamined optional consumers are acceptance limits; exhaustive optional-consumer
proof is not a prerequisite to preparing that candidate.

This step builds an immutable manifest and isolated bounded omitted-payload preview;
active FinishConfiguration, LoginGate promotion, network gameplay or deployment
still require the actual unfinished authentication/wire/chunk implementation gates.

Reject duplicate identifiers, missing declared holders/tag bindings, unresolved tag
members, cross-registry IDs and profile-bound violations before emitting a candidate
plan. Do not silently expand the32/45/three-tag profile or attach custom values to
negotiated core omission. Actual client NBT recovery, static-tag application and
complete compatibility require acceptance evidence.

## Provenance anchors only

All paths under reference/26.3/src/net/minecraft at the pin above:
SynchronizeRegistriesTask.java31/44; ServerConfigurationPacketListenerImpl.java84/150;
RegistrySynchronization.java34/73; TagNetworkSerialization.java29;
RegistryValidator.java11; NetworkRegistryLoadTask.java38..69;
RegistryLoadTask.java41; MappedRegistry.java294..337/378;
Level.java135..146; DamageSources.java47..77; DamageTypes.java10;
DimensionTypes.java33..38; TimelineTagsProvider.java18; Timelines.java25..39;
Biome.java53..62; RegistryDataLoader.java101; WolfVariant.java23; PigVariant.java25;
WolfVariants.java18; WolfSoundVariants.java14/48; PigVariants.java19/31;
PigSoundVariants.java14/40; FrogVariants.java18; CatVariants.java20;
CatSoundVariants.java14/38; CowVariants.java19/31; CowSoundVariants.java14/38;
ChickenVariants.java19/31; ChickenSoundVariants.java14/38;
ZombieNautilusVariants.java18/29; PaintingVariants.java13; TemperatureVariants.java7;
ResourceManagerRegistryLoadTask.java45..54. These locate factual derivations and
never become product source/data dependencies.

Narrow static-tag/eager-consumer follow-up anchors: VanillaBlockTagsProvider.java93;
Blocks.java647/1220/1987; ColorCollection.java160; WeatheringCopperCollection.java35;
MappedRegistry.java130/448..515; WorldLoader.java35..55; TagLoader.java192;
ReloadableServerResources.java82; TagNetworkSerialization.java59..70;
PalettedContainerFactory.java16..21; Entity.java306; LivingEntity.java284;
Player.java177; ServerClockManager.java39..55. Numeric block-ID derivation is a
registration construction trace, not a runtime dump: netherrack270+4*16=334,
magma_block553+10*16+2*8=729. No other tag datasets were exported.

Additional chunk anchors completing the earlier truncated parent transfer:
ClientboundLevelChunkWithLightPacket.java17; ClientboundLevelChunkPacketData.java30/91;
ClientboundLightUpdatePacketData.java18; ChunkAccess.java84; LevelChunkSection.java135/193;
PalettedContainer.java170/383; Strategy.java27; SimpleBitStorage.java54;
Heightmap.java40/139; ByteBufCodecs.java179; LevelLightEngine.java161; DataLayer.java41;
DimensionTypes.java38. [Existing chunk compatibility gaps](M62_SPAWN_CHUNK_FACTS_RELAY.md)
remain unchanged by this manifest step.
