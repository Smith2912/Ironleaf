# Play protocol coverage

Ironleaf targets Minecraft Java 26.3, protocol 777. The finite references for component IDs, field order, serializer IDs, inherited metadata layouts, and packet limits are the [pinned registry and protocol reference](https://github.com/Smith2912/minecraft-server-reference/tree/70d6596173e53d4191e0b815ccc6f1af45bda098) and the repository's protocol fixtures. The implementation uses original Rust and the existing workspace crates.

## Wire behavior

- Every ID from 0 through 121 decodes to a named variant of [ItemDataComponent](../crates/ironleaf-java/src/gameplay_inventory/components.rs). NBT-backed values retain a validated tag and offer a borrowed view. The compatibility input `Raw` goes through the same schema validation before encoding.
- A patch has a 65,536-byte budget. Nested stacks and component predicates share a depth limit of four. The creative slot handler rejects duplicate IDs, conflicting removals, invalid counts, and malformed or trailing data before mutating inventory.
- [Clientbound Play lists](../crates/ironleaf-java/src/multiplayer_packets.rs) check the declared count against the remaining bytes and the minimum encoded entry width. Variable-width encoders check the growing packet. The outer attribute list retains its 128-entry limit. Individual modifier lists can exceed 128.
- [Entity layouts](../crates/ironleaf-sim/src/entities/metadata.rs) include parent fields before class-specific fields. The simulation writes full spawn data and dirty updates. The Java reader independently decodes and re-encodes all 161 spawn layouts. Representative tests pin the expected index and serializer sequences. A layout test cannot establish the timing of every AI-driven update.

## Gameplay behavior

| Area | What the runtime applies |
| --- | --- |
| Inventory | Added and removed components, stack limits, wear, unbreakability, nested bundle and container contents, writable and signed books |
| Mining and placement | Tool speed, harvestability, wear, creative restrictions, adventure block sets and tags, property ranges, block NBT, block state overrides, both sign sides and wax |
| Equipment and combat | Slot restrictions, attribute operations, defense, attack speed and damage, charge and reach, weapon wear, partial blocking, shield delay and disable time, gliding, death protection |
| Item use | Nutrition and saturation, use duration, cooldowns, remainders, potion scaling, stew effects, effect application and removal, sounds, bounded teleport attempts, direct instruments, rocket flight and explosion count |
| Recipes and stations | Map IDs and post-processing, firework stars and rockets, banners, pottery, stew, copied book generation, nested shulker contents, material repair, enchantability, constant cooking and brewing fuel amounts |
| Storage blocks | Placed chest, barrel, and shulker contents, item and name locks, both halves of a double chest, and seeded loot generated once at placement |
| Entity items | Spawn egg variants, colors, collar state, names, and selected type-checked entity NBT fields. The server retains ownership of identity and position. |

See [runtime rules](../crates/ironleaf-integration/src/world_runtime/component_rules.rs), [recipe conversion](../crates/ironleaf-integration/src/world_runtime/crafting_components.rs), and [container rules](../crates/ironleaf-integration/src/world_runtime/container_components.rs).

## Remaining compatibility work

The gameplay milestone remains open. Examples include piercing and kinetic weapon actions, arbitrary partial component predicates, complex lock predicates and deferred loot generation on first open, specialized block transformations, bee and bucket restoration, jukebox and recipe unlock actions, and registry-backed fuel values and speed multipliers. Unknown predicate requirements deny the action. Client-rendered properties travel in the patch. Their appearance and the timing of metadata changes still require a live client comparison.

## Reproducible checks

```sh
cargo test --offline --locked --jobs 2 -p ironleaf-java
cargo test --offline --locked --jobs 2 -p ironleaf-sim --lib
cargo test --offline --locked --jobs 2 -p ironleaf-integration --features shared-snapshot-renderer --test play_components --test play_metadata
cargo test --offline --locked --jobs 2 -p ironleaf-integration --features shared-snapshot-renderer --lib live_combat_modifiers_shield_delay_thorns_and_totem_rescue
cargo test --offline --locked --jobs 2 -p ironleaf-integration --features shared-snapshot-renderer --lib container_hardening_and_bundle_selection
cargo test --offline --locked --jobs 2 -p ironleaf-playtest-host --lib -- phase2_combat_water phase2_use_item_on_offhand phase2_interact_non_attack --test-threads=2
```
