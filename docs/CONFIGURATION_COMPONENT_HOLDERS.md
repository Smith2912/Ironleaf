# Required component holders before configuration finish

The real Java 26.3 report disconnect-2026-10-17_23.19.01-client.txt identifies
Missing element ResourceKey[minecraft:trim_material / minecraft:redstone] during
Item.Properties.delayedHolderComponent, DataComponentInitializers.build and
RegistryDataCollector.updateComponents/collectGameRegistries at Finish. This is
the next observed dependency after the tag synchronization repair b86ddb2b.

## Finite fixed profile change

The previous 32-family profile omitted all trim material entries. The new fixed
profile includes the following observed dynamic item-component requirements:

| Registry | Required keys | Added |
| --- | --- | ---: |
| trim_material | amethyst, copper, diamond, emerald, gold, iron, lapis, netherite, quartz, redstone, resin | 11 |
| jukebox_song | 11, 13, 5, blocks, bounce, cat, chirp, creator, creator_music_box, far, lava_chicken, mall, mellohi, otherside, pigstep, precipice, relic, stal, strad, tears, wait, ward | 22 |
| decorated_pot_pattern | angler, archer, arms_up, blade, brewer, burn, danger, explorer, flow, friend, guster, heart, heartbreak, howl, miner, mourner, plenty, prize, scrape, sheaf, shelter, skull, snort | 23 |
| instrument | ponder_goat_horn | 1 |
| block_transformer | axe, hoe, shovel | 3 |
| chicken_variant | temperate, cold, warm | 2 (temperate already present) |
| damage_type | spear | 1 |

All names use the minecraft namespace. These 64 observed requirements add 63
entries, increasing the fixed selection from 45 to 108 entries across the same
32 families. Nine families remain empty. This is an explicit finite selection
from named requirements, not an imported/generated vanilla registry dataset.
Exact key sets and removal rejection are stated independently in packet tests.

New family lists use a fixed authored order, independent of stock raw ordinals.
Cold/warm chicken and spear are appended after the existing entries so prior
chicken and damage IDs remain stable. Registry-scoped IDs continue to derive
from the actual transmitted lists. Redstone is trim-material ID 9 in this
profile; the separately scoped damage spear is ID 25. These are profile IDs,
not claims about vanilla registration ordinals.

The additional names still use omitted value data only after this connection
echoes the exact minecraft/core/26.3 known-pack tuple. Every selected resource
name was found in the pinned existing official archive; no custom NBT value or
fallback is sent. There is no empty-pack fallback or unconditional Finish.

## Related tag and transitive reference checks

The existing 25 environmental damage members retain bypasses_shield membership.
Spear is not included by the observed shield-bypass resource and must not inherit
that membership simply because its holder is added. The source verifies the
fixed environmental prefix plus appended spear, resolves the selected names
through scoped IDs and retains the original 25-member tag capacity.

Selected transformer definitions refer to block tags air, turns_into_dirt_path
and turns_into_farmland. They use inline block-state-provider objects; no extra
synchronized block-state-provider holder is evident. Their builtin block/sound/
particle names and hoe loot identifier are not new synchronized registry imports.
The three tag names are present with explicitly unsupported empty original block
memberships, consistent with the limited tool policy described in
CONFIGURATION_TAG_SYNC.md. Stone's state/item mappings still do not establish a
raw block-registry ID. No new raw static block ID is guessed.

Cold and warm chicken resources name biome tags spawns_cold_variant_farm_animals
and spawns_warm_variant_farm_animals. A bounded recursive membership query over
seven named tag resources found that neither contains the sole transmitted biome,
plains. Both definitions therefore have empty membership under this profile.

The single Tags packet now has 55 definitions across seven groups. The old fire,
timeline and infiniburn bindings remain intact. Selected static equipment asset,
item/entity ID and server context-provider constants are distinguished from
synchronized dynamic holders. SmithingTemplateItem metadata names no trim-pattern
holder requirement, so trim_pattern is not expanded speculatively. This audit
does not establish complete transitive client initialization closure.

## Bounds and remaining gates

The preview remains 32 Registry Data frames plus one Tags frame, followed by the
separate Finish exchange. The exact fixed-manifest per-family ceiling changes
from 25 to 26 for the appended spear entry; the packet codec's existing 256-entry,
4096-byte frame/text, queued-byte, work and lifetime policies are not increased.
The existing outer work traversal charges every added registry entry and tag
name/member before output allocation. Payload lengths and current nested codec
limits are checked before frames are exposed.

The larger data plan requires four maximum-size cipher updates including offer
and Finish, compared with three previously. The host obtains this count from
the actual output plan; no new allowance, timer extension or bypass was added.
Exact known-pack echo, registry provenance, tag-before-Finish drain and Finish ACK
boundaries remain enforced. Authentication and connection cleanup are untouched.

The report proves the previous missing holder. Offline tests prove the revised
packet contains the finite required key set and refuses incomplete manifests.
Named empty tags, absent optional registries and unimplemented gameplay remain
compatibility gaps. A new actual client run must establish configuration
completion, world visibility and supported gameplay. No successful join or spawn
is claimed by this source change.

## Reference exposure and provenance

The authorized finite audit used the existing official server 26.3 archive:

- Outer SHA256: d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64
- Nested server JAR SHA256: a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6

Constant-pool field/method/string metadata was inspected in the eight previously
audited shared component/item/tool/armor/equipment/block classes, then in named
holder classes TrimMaterials, Instruments, JukeboxSongs, DecoratedPotPatterns,
BlockTransformers and the narrow helper classes considered by independent review.
Numeric jukebox field names THIRTEEN/ELEVEN/FIVE were checked against resource
identifiers 13/11/5. Selected resource JSON was inspected in memory for existence,
schema shape, holder/tag reference names and finite membership questions. Root
also viewed bounded excerpts of transformer/resource values while identifying
dependencies; this exposure is disclosed and no values were copied to product.

No game/reference class was loaded or executed, no method body was decompiled or
translated, and no archive, resource JSON, complete registry/tag dataset, asset
or new dependency entered the product/build/runtime graph. The client-specific
archive was unavailable; shared server metadata overapproximates possible eager
references and does not prove every client-specific path. Prior exposure remains
accurately disclosed without a clean-room or legal clearance claim.
