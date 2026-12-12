# Ironleaf

Ironleaf is a private, independently authored Rust Minecraft server targeting **Minecraft: Java Edition 26.3** (`protocol 777`, `world_version 5023`, `resource_pack 97.1`, `data_pack 121.0`). The active implementation, tests, and project-authored documentation are governed by the proprietary notice in [LICENSE](LICENSE), subject to the exclusions and retained notices in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (no legal-clearance guarantee is claimed; all workspace crates set `publish = false` and remain private).

## Architecture & Subsystems

The workspace is structured across 12 Rust crates (Edition `2024`, MSRV `1.85`, `#![forbid(unsafe_code)]`, with workspace-wide denials on `unwrap_used`, `expect_used`, `panic`, and `todo` in non-test code):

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
| `ironleaf-storage` | Anvil `.mca` region persistence, `level.dat`, player saves, container checkpoints, and crash-safe recovery. |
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

Use a Rust toolchain supporting Edition `2024` / MSRV `1.85` (offline builds require populated Cargo cache and locked dependencies in `Cargo.lock`):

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

- **Static & Unit/Integration Parity**: All 68 worldgen/structure/lighting items (`spec_02`) are aligned and verified at the algorithm, RNG, math, and Rust test-suite level across `ironleaf-world` and `ironleaf-integration`.
- **Empirical Live Gates**: Compile-time checks and unit/integration suites do not replace live Java vanilla `.mca` world-diffing or full external client playtesting, which remain separately gated under [AGENTS.md](AGENTS.md).

## Documentation & Governance

- [AGENTS.md](AGENTS.md) — workspace coordination rules, reference boundaries, and approval gates
- [BRANCH_REVIEW.md](BRANCH_REVIEW.md) — branch review and qualification rules
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — crate boundaries and system architecture
- [docs/PROVENANCE.md](docs/PROVENANCE.md) — clean-room provenance and external specification records
- [LICENSE](LICENSE) & [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) — licensing scope and excluded material
