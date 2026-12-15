# Ironleaf

Ironleaf is a public, independently authored Rust Minecraft server targeting **Minecraft: Java Edition 26.3** (`protocol 777`, `world_version 5023`, `resource_pack 97.1`, `data_pack 121.0`). Active project-authored code, tests, and documentation are dual-licensed under **MIT OR Apache-2.0** ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE), [LICENSE](LICENSE)), subject to the exclusions in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (all workspace crates keep `publish = false`).

## Architecture & Subsystems

The workspace is structured across 12 Rust crates (Edition `2024`, MSRV `1.89`, `#![forbid(unsafe_code)]`, with workspace-wide denials on `unwrap_used`, `expect_used`, `panic`, and `todo` in non-test code):

| Crate | Responsibility |
| --- | --- |
| `ironleaf-model` | Core coordinate/geometry primitives, 26.3 block/item/biome registries, states, components, and metadata types. |
| `ironleaf-nbt` | Canonical network/disk NBT serialization and bounded decoding. |
| `ironleaf-wire` | VarInt/VarLong primitives, packet framing, zlib compression thresholds, and AES/CFB8 stream cipher support. |
| `ironleaf-java` | Java numeric semantics, direct/paletted chunk section wire codecs, heightmaps, and lighting nibble layouts. |
| `ironleaf-session-policy` | Protocol state transitions, admission bounds, rate/buffer limits, and authentication policies. |
| `ironleaf-world` | Vanilla-compatible Overworld/Nether/End worldgen, structures, carvers, biomes, surface rules, block updates, and chunk light engine. |
| `ironleaf-sim` | Authoritative gameplay simulation: physics/swimming/drowning, mining/hardness/tools, crafting/smelting, inventory custody, combat, effects, redstone, fluids, mob AI, villagers, and End Dragon fight. |
| `ironleaf-integration` | Resident chunk editing, `3x3` shape-aware neighbor lighting, Play-phase synchronization, and vanilla chunk streaming adapter. |
| `ironleaf-storage` | Binary `ILRG v3` + `IL3X` world/player/entity/tick/dragon checkpoints, crash-safe atomic writer, and an opt-in [26.3 Anvil store](docs/ANVIL.md). |
| `ironleaf-host` | Handshake, Login/Auth, Configuration, command dispatch, chat, bossbars, scoreboards, and Play session runtime. |
| `ironleaf-status-host` | Server List Ping (SLP) status and legacy query responder. |
| `ironleaf-playtest-host` | Runnable server binary (`ironleaf-railway-playtest`) and end-to-end multiplayer/deployment integration harness. |

### World Generation, Structures & Lighting (`ironleaf-world` + `ironleaf-integration`)

- **PRNG & Noise**: `Xoroshiro128PlusPlus`, `LegacyRandomSource`, `WorldgenRandom` (`BitRandomSource` + `MarsagliaPolarGaussian`), MD5 positional factories, `PerlinNoise`/`NormalNoise` (left-to-right `f64` sum matching `DoubleStream.sum`), `BlendedNoise`, and 64 noise definitions.
- **Density, Terrain & Biomes**: Overworld/Nether/End `NoiseRouter` and 55 `DensityFunction` graphs, `NoiseBasedAquifer`, `OreVeinRule`, `SurfaceSystem` surface rules, `CaveWorldCarver`/`CanyonWorldCarver` + `applyCarvingMask`, `Beardifier` terrain adaptation (`fastInvSqrt`), 67 biomes with `MultiNoiseBiomeSource` + `TheEndBiomeSource`, and SHA-256 `BiomeManager` `4x4x4` Voronoi zoom.
- **Features & Trees**: Persistent `writeRadius = 1` chunk decoration (`Carvers -> Features`), `FeatureSorter` topological step ordering across `3x3` biome neighborhoods, LIFO `FeaturePlacer`, placement modifiers (`CountOnEveryLayer`, etc.), cave/geode/ore/sculk/speleothem/patch/fungus/spike/dungeon placers, `TreeFeature`, all 10 `TrunkPlacer`s, all 12 `FoliagePlacer`s, `MangroveRootPlacer`, and all 11 `TreeDecorator`s.
- **Structures**: `ConcentricRings` and `RandomSpread` planning, all 15 dedicated structures (`BuriedTreasure`, `DesertPyramid`, `JungleTemple`, `SwampHut`, `OceanMonument`, `Stronghold`, `Mineshaft`, `NetherFortress`, `Igloo`, `Shipwreck`, `OceanRuin`, `RuinedPortal`, `NetherFossil` with `NoiseColumn` floor checks, `EndCity`, `WoodlandMansion`), plus `JigsawPlacement` (`VoxelShape` intersection checks), `StructureTemplatePool`, and structure processors (`GravityProcessor`, `BlockAge`, `BlackstoneReplace`, `LavaSubmergedBlock`, etc.).
- **Lighting**: Directional `VoxelShape` 6-face light occlusion across all 15 MC 26.3 `useShapeForLightOcclusion` block classes (`vanilla_light_shape_props`), `ChunkSkyLightSources`, out-of-world Layer 0 & Top padding layers, and stateful incremental `ChunkLightEngine` wired into live integration chunk edits and wire encoding (`ChunkEditor`, `VanillaStreamingAdapter`, `loading_chunk`).

## Build and Validation

The minimum Rust version is `1.89.0` for Edition `2024` and the standard library file locks used by storage. The repository and Railway builds stay pinned to `1.99.0`. CI runs workspace tests and native Railway checks at the minimum. The native host also requires OpenSSL 3.5.9 as configured in the Railway build. Offline builds require a populated Cargo cache and the dependencies in `Cargo.lock`.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --jobs 2 -- -D warnings
cargo test --workspace --jobs 2
```

For offline/locked CI-equivalent checks:

```sh
cargo check --workspace --all-targets --offline --locked -j 2
cargo test --workspace --offline --locked -j 2
```

## Verification Status & Scope

- **Static coverage** includes all 68 worldgen, structure and lighting items in `spec_02`. The [26.3 comparison](docs/WORLDGEN_26_3_COMPARISON.md) matched every sampled block state and light value with the documented chunk orders.
- **Live verification** covered 24 saved vanilla chunks across two seeds and all three dimensions. Full external client playtesting remains open.

## Project Completion Checklist (MC Java 26.3 1:1 Parity)

This living checklist tracks completed work (`✅ **Done**`) vs. remaining 1:1 parity gaps (`⏳ **Todo**`) across all 12 workspace crates against the Minecraft: Java Edition `26.3` server baseline (`protocol 777`, `world_version 5023`) — **`47 / 55` milestone items complete**.

### Overall Domain Scorecard

| Domain | Progress | Primary Crates | Current State |
| --- | :---: | --- | --- |
| 1. Transport, Framing, Crypto & NBT | ✅ `7/7` | `ironleaf-wire`, `ironleaf-nbt`, `ironleaf-session-policy`, `ironleaf-java` | Rich inventory text, wire profiles and [live Mojang login](docs/ONLINE_LOGIN_VERIFICATION.md#live-railway-login) verified |
| 2. Handshake, Status, Login & Configuration | ✅ `6/6` | `ironleaf-java`, `ironleaf-status-host`, `ironleaf-playtest-host` | [Protocol 777 startup and negotiation](docs/CONFIGURATION_PROTOCOL_777.md) cover both pack paths and all 15 tag groups |
| 3. Play Codecs, Components & Entity Metadata | 🚧 `7/8` | `ironleaf-java`, `ironleaf-sim`, `ironleaf-integration`, `ironleaf-playtest-host` | All `122` components have typed codecs and all `161` entity types have metadata layouts. [Specialized gameplay behavior](docs/PLAY_COMPONENTS.md) remains open. |
| 4. Worldgen, Structures & Lighting (`spec_02`) | ✅ `5/5` checks run | `ironleaf-world`, `ironleaf-integration` | [24/24 chunks matched in grouped replay](docs/WORLDGEN_26_3_COMPARISON.md). Generation order affects the result. The [earlier seed 0 comparison](docs/QUALIFICATION.md#observed-seed-0-differences) found differences |
| 5. Block Updates, Fluids, Ticks & Redstone | ✅ `6/6` | `ironleaf-model`, `ironleaf-world`, `ironleaf-sim`, `ironleaf-integration`, `ironleaf-storage`, `ironleaf-host`, `ironleaf-playtest-host` | Implemented and tested locally. Live parity remains unverified. |
| 6. Survival Simulation: Combat, Crafting, Smelting & Loot | 🚧 `5/6` | `ironleaf-sim`, `ironleaf-integration`, `ironleaf-java`, `ironleaf-playtest-host` | Dynamic recipes, workstation rules, loot and click validation tested. Java combat comparison pending. |
| 7. Entities, Physics, Mob AI, Villagers & Dragon | ✅ `5/5` *(Rust implementation)* | `ironleaf-sim`, `ironleaf-integration`, `ironleaf-playtest-host` | Movement, vehicles, projectiles, AI, spawning, village life and the dragon fight have Rust tests. Live comparison remains open. |
| 8. Live Server, Commands & Gameplay Systems | 🚧 `2/5` | `ironleaf-playtest-host`, `ironleaf-integration`, `ironleaf-host` | Live Play, 46 command roots including aliases, chat verification, scoreboards and gameplay events. [Coverage and limitations](docs/MULTIPLAYER_PLAY.md) |
| 9. Persistence & Save Format | ✅ `3/3` | `ironleaf-storage` | Binary `ILRG v3` + `IL3X` checkpoints and opt-in [Anvil storage](docs/ANVIL.md) with V3 actor NBT |
| 10. Ops, CI, Vanilla Oracle & Client Acceptance | 🚧 `1/4` | `deploy/`, `.github/` | [Qualification and comparison results](docs/QUALIFICATION.md). External client acceptance and deployment pending |
| **Total** | **`47/55`** | **All 12 Crates** | **`47` Done / `8` Todo** |

---

### 1. Transport, Wire Framing, Compression, Crypto & NBT (`7/7` Done)
- ✅ **Done** — Canonical VarInt (`<= 5` bytes), VarLong (`<= 10` bytes), MC UTF-16 bounded strings, length/data-length framing, and Zlib threshold (`256`B) compression (`ironleaf-wire`).
- ✅ **Done** — Network unnamed-root NBT (`0x0a ... 0x00`) and named disk NBT tag readers/writers (`ironleaf-nbt`).
- ✅ **Done** — MUTF-8 `TAG_String` encoding/decoding (`U+0000`, astral CESU-8 surrogates) across NBT, configuration, inventory, and multiplayer text codecs (`ironleaf-nbt`, `ironleaf-java`).
- ✅ **Done** — All 7 MC `26.3` `ComponentSerialization` content types (`text`, `translatable`, `keybind`, `score`, `selector`, `nbt`, `object`) in `NbtTextComponent`.
- ✅ **Done** — Inventory names, lore and inline trim descriptions share the bounded multiplayer text codec for rich formatting, translations, nested components, click events and hover events. Unsupported structures retain a `RawTag` fallback.
- ✅ **Done** — `ironleaf_wire::profile::resolve(Target::Java26_3)` supplies protocol `777` and three-byte frame limits to the Java session and status paths.
- ✅ **Done** — On 2026-12-13, a client using Java 26.3 protocol `777` passed [live Mojang `hasJoined` verification](docs/ONLINE_LOGIN_VERIFICATION.md#live-railway-login) and reached Play on Railway. Linux OpenSSL `3.5.9` offline tests cover RSA-1024, AES-128-CFB8 and the signed session hash under `--features railway-playtest`. Native Windows builds of this feature are unsupported.

### 2. Handshake, Status, Login & Configuration Protocol (`6/6` Done)
- ✅ **Done** — MC `26.3` Handshake (`1` Status, `2` Login, `3` Transfer) and Server List Ping JSON (`"26.3"`, `protocol 777`, `Ping`/`Pong`).
- ✅ **Done** — Full Login state machine (`Hello`, `Key`, `CustomQuery`/`Answer`, `LoginCompression`, `LoginFinished` with `UUID sessionId`, `LoginAcknowledged`, `LoginDisconnect`).
- ✅ **Done** — Configuration codec coverage including `CustomClickAction`, `ServerLinks`, `CustomReportDetails`, `ResourcePackPush`/`Pop`, `ShowDialog` (context-free compound), `SelectKnownPacks`, `RegistryData`, `UpdateTags`, and `Disconnect` NBT.
- ✅ **Done** — Protocol 777 status reports `enforcesSecureChat: false` with or without a favicon. Login enforces UTF-16 limits of 16 units for player names and 64 / 32,767 / 1,024 for property names, values and signatures.
- ✅ **Done** — Multiplayer startup sends `minecraft:brand`, optional `ServerLinks` (`0x11`, configured by `IRONLEAF_BUG_REPORT_URL`), `minecraft:vanilla` enabled features (`0x0d`) and the known-pack offer.
- ✅ **Done** — [Full registry negotiation](docs/CONFIGURATION_PROTOCOL_777.md) preserves IDs across both paths. An exact core echo permits omitted values. Other valid selections receive inline NBT for all 432 entries in 32 registries. Both paths send 15/15 tag groups, including `minecraft:point_of_interest_type`.

### 3. Play Protocol Codecs, Data Components & Entity Metadata (`7/8` Done)
- ✅ **Done** — Register wire IDs and round-trip codecs for all `144 / 144` clientbound (`0x00..=0x8f`) and `69 / 69` serverbound (`0x00..=0x44`) Play packets in `multiplayer_packets.rs`.
- ✅ **Done** — Byte-exact `LevelChunkWithLight`, `LightUpdate`, `PalettedContainer`, `4x4x4` biome palettes, heightmaps, and block-entity NBT wire framing (`ironleaf-java`).
- ✅ **Done** — MC `26.3` stepped `EntityPositionSync` (`PositionPath::Stepped`), `MoveEntity` `VecDelta` steps, multi-clock `SetTime`, and `ShowDialog` compound NBT validation.
- ✅ **Done** — Typed Rust encoding and decoding for all `122 / 122` data components (`0..=121`), including nested stacks, holder sets, registry references, direct values, and bounded NBT. The creative inventory handler validates patches before changing a slot.
- ✅ **Done** — All `44 / 44` `SynchedEntityData` serializer codecs (`0..=43`), player metadata indices `15..=20`, and `ItemEntity` stack metadata patches.
- ⏳ **Todo** — Complete [component gameplay semantics](docs/PLAY_COMPONENTS.md). The runtime uses overrides for combat, mining, adventure predicates, equipment, consumption, crafting, books, bundles, fireworks, signs, container locks and loot, and entity variants. Kinetic attacks, partial component predicates, and registry-backed effects still need work.
- ✅ **Done** — Entity-specific metadata layouts for `161 / 161` registered types, including inherited fields, mob variants, sizes, enderman carried blocks, shulker peek, armor stand rotations, and display entities. Iron golem cracks follow health.
- ✅ **Done** — Uncapped clientbound lists use packet byte budgets. Explicit limits remain in force, including `128` attribute snapshots per update.

### 4. World Generation, Structures & Chunk Lighting (`5/5` checks run — `24/24` chunks matched in grouped replay)
- ✅ **Done** — **PRNG, Noise, Density, Terrain & Biomes (`17/17`)**: `Xoroshiro128++`, `LegacyRandomSource`, `WorldgenRandom` (`BitRandomSource` + `MarsagliaPolarGaussian`), MD5 positional seeds, left-to-right `NormalNoise`, `BlendedNoise`, `64` noise defs, `55` density graphs, Overworld/Nether/End `NoiseRouter`, `NoiseBasedAquifer`, `OreVeinRule`, `Beardifier` (`fastInvSqrt`), `SurfaceSystem` surface gradient, `67` biomes, SHA-256 `BiomeManager` `4x4x4` Voronoi zoom, and `4` carvers + `applyCarvingMask`.
- ✅ **Done** — **Staging, Features & Trees (`27/27`)**: `128`-chunk `proto_cache` persistent `writeRadius = 1` (`Carvers -> Features`), deferred `EndPodiumInactive`, `FeatureSorter` topological step ordering over `3x3` biome neighborhoods, LIFO `FeaturePlacer`, `CountOnEveryLayer`, all non-tree placers, `TreeFeature`, all `10` `TrunkPlacer`s, all `12` `FoliagePlacer`s, `MangroveRootPlacer`, and all `11` Y-sorted `TreeDecorator`s.
- ✅ **Done** — **All 15 Dedicated Structures, Jigsaw & Processors (`19/19`)**: `ConcentricRings` + `RandomSpread`, all `15` dedicated non-Jigsaw builders (incl. `NetherFossil` `NoiseColumn` floor checks in `findGenerationPoint` and clean Cold `OceanRuin` overlays), `JigsawPlacement` exact `VoxelShape` intersection checks (`sourceFree` / `0.25`-deflated AABB), `StructureTemplatePool` (`ListPoolElement` / `FeaturePoolElement`), and `GravityProcessor(WorldSurfaceWg, -1)` + structure processors.
- ✅ **Done** — **Chunk Lighting (`5/5`)**: `DataLayer` masks, directional `VoxelShape` 6-face light occlusion across all `15` `useShapeForLightOcclusion` block classes (`vanilla_light_shape_props`), `ChunkSkyLightSources`, out-of-world `Layer 0` & `Top` padding layers, stateful incremental `ChunkLightEngine`, and live `ironleaf-integration` shape-aware lighting wiring (`ChunkEditor`, `VanillaStreamingAdapter`, `loading_chunk`).
- ✅ **Done** — The [owner-approved Java 26.3 comparison](docs/WORLDGEN_26_3_COMPARISON.md) reached **100% agreement in the grouped replay**. Across seeds `12345` and `-2026`, all 1,835,008 block states and 3,670,016 sky and block light values matched in the [24 sampled chunks](docs/worldgen-26.3-results.jsonl). Relighting the saved blocks also matched exactly.

**Scope of the result.** Neighboring chunks can change one another during generation. We selected a serpentine traversal for the Overworld and column traversal for the Nether and End after testing both against the saves. The server's actual scheduling order is unknown. The [original independent-chunk test](docs/worldgen-26.3-controls.jsonl) still differs at 3,351 block states and 610 block light values, down from 24,250 and 37,710. Sky light matched throughout. A [second vanilla run](docs/WORLDGEN_26_3_COMPARISON.md#repeatability-of-the-vanilla-reference) for seed `-2026` differed from the first at 28 block states. General vanilla parity remains open.

### 5. Block Updates, Fluids, Scheduled/Random Ticks & Redstone (`6/6` Done)
- ✅ **Done** — Depth-first LIFO `CollectingNeighborUpdater` propagation (`block_updates.rs`), `SpongeBlock` / `WetSpongeBlock` water absorption & Nether dry, `CopperBulbBlock` rising-edge toggle, `Shapes.mergedFaceOccludes`, `LavaFluid.getSpreadDelay`, and live `world_runtime` dispatch for `Block`/`Fluid`/`Redstone`/`Fire`/`FallingBlock` scheduled ticks.
- ✅ **Done** — Neighbor updates use the block tags sent during Configuration, directional face flags and collision shapes. Coverage includes amethyst buds and clusters, bells, dripleaves, candles, conduits, corals, hanging roots, lanterns, mangrove propagules, sea pickles, signs, chorus plants and flowers. Waterlogged blocks schedule fluid ticks and restore water on support loss.
- ✅ **Done** — Scaffolding, farmland, leaves, bamboo, growing plant heads and big dripleaves recheck support or distance one tick later. Restoring support before the deadline prevents a break.
- ✅ **Done** — `TickRng` uses `Xoroshiro128++`. The runtime handles lava ignition, 20-tick bubble-column checks, loot-table drops for washed-away blocks, copper ageing, configured sapling trees, turtle eggs, budding amethyst, nylium and eyeblossoms. Dried ghasts use scheduled hydration ticks.
- ✅ **Done** — Automation handles piston events `0/1/2`, sticky short pulses, moving blocks, experimental wire propagation, crafter recipes and slot masks, sided hopper transfers, double chests, item pickup and `7/8`-tick cooldowns. Dispensers use item components for armor, potions, tools and filled shulker boxes. Brewing stands retain custom bottle data across transfers and reloads. The host runs scheduled functions from persistent timers. Portal lookup ranks nearby portal blocks by distance and height. Creation searches in a spiral for clear exits before trying narrow sites or a forced platform.
- ✅ **Done** — Sculk sensors and calibrated sensors handle vibration frequencies `1..=15`, travel time, wool occlusion, resonance and cooldowns. Player identity travels with the vibration to the shrieker. Nearby players share warning levels, with cooldowns, decay, darkness and warden spawning. Catalysts convert XP into charges that spread sculk, veins, sensors and shriekers. Checkpoints preserve vibrations, active shriekers, warning history, charges and the random stream.

**Scheduled functions.** At startup the multiplayer host loads `functions/<namespace>/<path>.mcfunction` under the configured region save directory. For example, an operator can run `/schedule function demo:reset 5s` for `functions/demo/reset.mcfunction`. The default mode replaces earlier calls. Use `append` for additional deadlines or `/schedule clear demo:reset` to cancel. Embedders can register ordered tags with `register_function_tag`. The host supports time changes, weather, gamerule assignments, `setblock` with `keep` or `replace`, and scheduling. It accepts up to 256 functions, 16 KiB per file and 64 commands per function or tag. It dispatches up to 16 due calls per tick.

**Verification scope.** Section 5 counts local implementations. The Rust tests cover wire notifications, portal site preference, component transfers, callback ordering, sculk timing and checkpoint restoration. Exact notification order, portal choices, catalyst spread and warning timing still need comparison with a live 26.3 server.

### 6. Survival Simulation: Combat, Crafting, Smelting & Loot (`5/6` Done)
- ✅ **Done** — Live `WorldRuntime` combat modifiers (`is_in_water_at`, `is_climbing_at`, armor toughness, shield cooldown/durability, thorns retaliation, `40` status effects, `43` enchantments, Totem of Undying).
- ✅ **Done** — Static `2,042` crafting/smelting/blasting/smoking/campfire/stonecutting/smithing recipes, `20` live `RuntimeContainerKind`s, all `7` `ContainerClickMode`s (`QuickCraft -999` incl.), and transient menu slot return/drop on close.
- ✅ **Done** — `1,447` loot tables with fortune/looting/silk-touch, `CopyState`, `CopyComponents`, and `Filtered` loot functions.
- ✅ **Done** — Special recipes preserve components for fireworks, tipped arrows, map extending and cloning, shields, shulker boxes, decorated pots, suspicious stew and book cloning. Workstation tests cover anvil costs and conflicts, grindstone curses and XP, smithing trims, blocked furnace outputs and fuel remainders.
- ✅ **Done** — Loot supports `EntryGroup`, `SequentialEntry`, `SlotLoot`, contextual predicates and `apply_bonus` stack splitting. The server checks container validity, `state_id` and `HashedItemClaim` predictions for changed slots and the cursor. Incorrect claims and unsupported compound hashes trigger an authoritative resync.
- ⏳ **Todo** — Compare Ironleaf against Java `26.3` for armor → Resistance → EPF, Mace smash, Breach, Density, Wind Burst, Trident Channeling, Riptide and `#sensitive_to_impaling`. Rust tests cover the calculations, impacts and launch behavior. Multiplayer tests check same-dimension `UpdateAttributes` (`0x86`) broadcasts.

### 7. Entities, Physics, Mob AI, Villagers & Bosses (`5/5` Done — Rust implementation)
- ✅ **Done** — All `161` registered entity types, pushing and `maxEntityCramming`, `391` villager trades across `68` trade sets, gossip, demand and Hero discounts, plus the dragon’s `11` combat phases, crystal healing, exit podium and `20` gateways.
- ✅ **Done** — [Movement and geometry](crates/ironleaf-sim/src/entities.rs) resolve Y first and then the dominant horizontal axis, test sorted step heights, collide with boats, shulkers and the world border, and share pose and age scaling between eye positions and hitboxes.
- ✅ **Done** — [Vehicles](crates/ironleaf-sim/src/entities/vehicles.rs) use boat water and land states, buoyancy, rider inputs and bounded multi-segment rail travel for all seven minecart types. [Projectiles](crates/ironleaf-sim/src/entities/flight.rs) cover arrow drag and gravity, Loyalty returns, wind bursts, pearl teleports, stronghold guidance and shulker bullet steering. Fishing hooks check open water for loot.
- ✅ **Done** — [Mob AI](crates/ironleaf-sim/src/mob_behaviors.rs) arbitrates conflicting goal flags and uses scheduled sensors, expiring memories and villager activities. [Navigation](crates/ironleaf-sim/src/mob_behaviors/navigation.rs) uses floating-point A* costs, terrain penalties and walk, swim, amphibious and flight evaluators. Natural spawning checks biome, light, local caps and spawn potential across three pack attempts.
- ✅ **Done** — [Villagers](crates/ironleaf-sim/src/mob_behaviors/village.rs) claim beds, job sites and bells. Weakness and a golden apple start a timed cure that records gossip about the player. The [dragon fight](crates/ironleaf-sim/src/ender_dragon.rs) uses a 24-node A* graph and flight history for multipart hitboxes. Four crystals start the ritual, including a `400`-tick pillar stage that aborts if a ritual crystal breaks.

**Verification scope** — The count covers the Rust implementation. The tests check all 576 dragon node pairs, individual pillar ticks, collision cases, AI decisions, inventory changes and projectile outcomes. A live Java 26.3 comparison of every species, pose, vehicle trajectory and spawn distribution remains open. Command carts currently dispatch `say`, `summon` and `setblock` (replace or keep) in loaded areas. Spawner carts use the default pig payload. Full command support and vanilla entity save data remain under sections 8 and 9.

### 8. Live Multiplayer Server, Commands & High-Level Gameplay (`2/5` Done)
- ✅ **Done** — Unified `WorldRuntime` Play loop: login/config/spawn join flow, `ChunkBatch` streaming (`r=12`), block breaking/placing, eating/bows/shields/buckets, sleep night-skip, Nether/End portals, and live handlers for core movement/inventory/chat/sign/creative/pick-item/difficulty/gamemode packets.
- ✅ **Done** — Enforce server-side player movement anti-cheat/collision bounds, `hasClientLoaded()` packet gating, RTT `KeepAlive` timeout + latency updates, and `GameRules` (`59` rules).
- ⏳ **Todo** — Finish Play handler coverage. The server now handles chat acknowledgements, recipe settings, advancement tabs, pongs, statistics requests, tag queries, limited command minecarts and bounded editor updates. It sends player chat, titles, particles, tab headers, objectives, scores, teams, advancement and map updates. Full reconfiguration, command block execution, structure and jigsaw generation, and test/debug workflows remain open.
- ⏳ **Todo** — Complete the Brigadier command set and signed-chat interoperability. The server advertises up to **46 roots including aliases** against the roadmap target of 97 commands. It verifies RSA signatures and a 20-message acknowledgement window when a chat authority is configured. Remaining work includes more commands, selectors, argument types and live client tests.
- ⏳ **Todo** — Complete the gameplay systems. Five original Ironleaf advancements, basic statistics, scoreboards, teams, paid beacon effects, conduit pulses, map exploration, jukeboxes, anchors, lodestones and bounded encounter loops are wired alongside books, fishing and flight. The full advancement and statistics catalogs, encounter behavior and restart persistence remain open.

See [Multiplayer Play coverage](docs/MULTIPLAYER_PLAY.md) for command permissions, signed chat configuration, resource limits and test commands.

### 9. Persistence & Vanilla Anvil Save Format (`3/3` Done)
- ✅ **Done** — Crash-safe binary checkpoint persistence (`ILRG v3` + `IL3X`, scheduled/fluid/redstone ticks, item components, entities, End Dragon fight, `AsyncRegionWriter`).
- ✅ **Done** — [MC `26.3` Anvil disk storage](docs/ANVIL.md) alongside the checkpoint host. `AnvilStore` handles `session.lock`, per-dimension `dimensions/<ns>/<path>/{region,entities,poi}/r.<rx>.<rz>.mca` and external `.mcc` files, GZip `level.dat` and `level.dat_old`, `players/data/<uuid>.dat`, `players/{advancements,stats}/<uuid>.json`, and `data/<ns>/<path>.dat` SavedData. `SerializableChunkData` supports `id`/`properties` block states, biome palettes, SimpleBitStorage, light, heightmaps, structures and tick lists.
- ✅ **Done** — Furnace, smoker and blast furnace NBT uses Int `cooking_time_spent`, `cooking_total_time`, `lit_time_remaining` and `lit_total_time`, plus `speed_multiplier` and `RecipesUsed`. `StoredPlayerV3` and all stored entity variants round-trip through NBT with namespaced fields for Ironleaf-specific state.

The live host continues to use ILRG. Local tests cover synthetic files and generated terrain. Live vanilla interoperability remains under section 10.

### 10. Operations, CI, Live Vanilla Oracle & Client Acceptance (`1/4` Done)
- ✅ **Done** — Local Windows verification green after latest Track A edits (`cargo fmt --all -- --check` exit `0`, `cargo clippy --workspace --all-targets --jobs 2 -- -D warnings` exit `0` / `0` warnings, `ironleaf-host` `450` passed / `0` failed / `1` pre-existing ignored, `ironleaf-sim` `234` passed / `0` failed, `ironleaf-integration --lib world_runtime` `19` passed / `0` failed [`109` filtered], `ironleaf-playtest-host` `259` passed / `0` failed; prior `ironleaf-world` `45` suites / `520/520` & Wave B3 12-crate workspace baseline `273` suites / `2,706` passed / `1` pre-existing ignored).
- ⏳ **Todo** — Verify Linux qualification on `main` after the fixes land. OpenSSL `3.5.9` and `--features railway-playtest` passed on [alpha `166249da`](https://github.com/Smith2912/Ironleaf/actions/runs/49082796502) and [PR #14 `8e9fc160`](https://github.com/Smith2912/Ironleaf/actions/runs/49083315239). [Main `dd68ace7`](https://github.com/Smith2912/Ironleaf/actions/runs/49081387692) failed two integration tests. See [qualification results](docs/QUALIFICATION.md#december-13-qualification-runs).
- ⏳ **Todo** — Complete live vanilla `26.3` comparisons and external client survival, combat, redstone, mob, portal and dragon acceptance. The [archived Overworld comparison](docs/QUALIFICATION.md#observed-seed-0-differences) found 6,822 block state, 7,376 sky light and 51 block light differences across 884,736 cells. The [Section 4 replay](docs/WORLDGEN_26_3_COMPARISON.md) covered two other seeds in all three dimensions. Independent generation and gameplay acceptance with a signed-in client remain open.
- ⏳ **Todo** — Refresh Railway deployment once live client acceptance and persistence/gameplay milestones are signed off (`AGENTS.md` approval required).

---

### How We Maintain This Checklist
- Update `⏳ **Todo**` -> `✅ **Done**` (and bump section/table counts) only after code lands, compiles with `0` Clippy warnings, and passes targeted unit/integration or live verification tests.
- Keep empirical/live items `⏳ **Todo**` until observed directly against a running server or client.

## License

Original Ironleaf source code, tests, and project-authored documentation are dual-licensed under either:

- **MIT License** ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)

at your option (see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for historical revisions and excluded third-party notices).

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Ironleaf by you, as defined in the Apache-2.0 license, shall be dual-licensed as above, without any additional terms or conditions.

## Documentation & Governance

- [CONTRIBUTING.md](CONTRIBUTING.md) — contributor workflow, clean-room requirements, Rust safety standards, and PR checks
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) — community behavior expectations
- [SECURITY.md](SECURITY.md) — private vulnerability reporting policy
- [AGENTS.md](AGENTS.md) — workspace coordination rules, reference boundaries, and approval gates
- [BRANCH_REVIEW.md](BRANCH_REVIEW.md) — branch review and qualification rules
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — crate boundaries and system architecture
- [docs/PROVENANCE.md](docs/PROVENANCE.md) — clean-room provenance and external specification records
- [LICENSE](LICENSE), [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE) & [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) — dual-license terms and excluded material
