# Ironleaf roadmap

The target is exact Minecraft Java Edition 26.3 behavior. Every stage is currently
unproven and must stay described that way until its comparison gates pass. A
build result or visual resemblance is insufficient. Pending patches stay on
separate branches and are not part of the imported baseline.

## 1. World generation

Prioritize exact vanilla world generation before other gameplay expansion.
Use the exact Java 26.3 release as the comparator, with pinned seed, dimension,
coordinates, generator settings, and datapacks. Compare biome selection, terrain
and noise, surface rules, carvers, structures, features, decoration order,
heightmaps, and resulting block states across positive/negative coordinates,
chunk boundaries, multiple seeds, and all supported dimensions. Record remaining
mismatches and deterministic repeatability. Do not replace byte/state comparisons
with screenshots or claims inferred from the existing implementation.

## 2. Entities

After the worldgen comparison gate passes, address spawning/despawning, tick
ordering, movement/collision, AI goals and navigation, attributes, effects,
combat, drops, tracking packets, and persistence. Compare reproducible vanilla
26.3 scenarios and side effects, including plugin events. Separate entity types
and subsystems into independently reviewable changes.

## 3. Players and inventory

After the entity gate passes, address player state, movement and prediction,
interactions, inventories/containers, item use, equipment, crafting, combat,
hunger/experience, death/respawn, and save/reload behavior. Compare exact packet
and state outcomes against vanilla 26.3, including rejected actions and boundary
conditions. Existing inventory/save fixes are baseline work, not parity proof.

## Evidence required for each stage

Pin the baseline and candidate commits, exact vanilla release and comparator
inputs. State which cases passed, which differed, and which were not compared.
Keep private machine evidence, worlds/player data, licensed Java references,
and secrets outside Git. Commit only reviewed, shareable tests or sanitized
comparison summaries. Have a human exercise player-visible changes with a real
client and capture the expected behavior before opening a pull request. Treat
crossplay, performance, durability, and plugin compatibility as separate claims
requiring their own evidence.
