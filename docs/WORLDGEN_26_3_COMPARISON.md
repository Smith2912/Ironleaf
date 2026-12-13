# Java 26.3 world generation and lighting comparison

**The grouped replay matched all 24 sampled chunks.** Across seeds `12345`
and `-2026`, Ironleaf produced the same block states and both light channels
as the saved Java 26.3 worlds at all 1,835,008 positions. The
[per-chunk report](worldgen-26.3-results.jsonl) records the traversal order,
SHA-256 digests of decompressed chunk NBT and Ironleaf output, and mismatch
counts. The rerun used the same saved chunks as the earlier comparison.

| Dimension | Positions | Block state differences | Sky light differences | Block light differences | Sky / block differences after relighting saved blocks |
| --- | ---: | ---: | ---: | ---: | ---: |
| Overworld | 786,432 | 0 | 0 | 0 | 0 / 0 |
| Nether | 524,288 | 0 | 0 | 0 | 0 / 0 |
| End | 524,288 | 0 | 0 | 0 | 0 / 0 |
| **Total** | **1,835,008** | **0** | **0** | **0** | **0 / 0** |

## How traversal affects the result

The server received one `forceload` request for a 2×2 area in each dimension.
Decoration can write into neighboring chunks. A mineshaft carved before a
moss patch changes which floors can support plants. A basalt deposit changes
the rock available to later deposits. Generating one isolated chunk at a
time therefore tests different initial conditions.

We compared two traversals across the full sample and selected the matching one
for each dimension **after comparing against the saves**. The selection was
the same for both seeds. The saves do not record the server's actual execution
order. The result establishes an exact replay for these inputs. It cannot
establish universal parity or predict how a live server will schedule chunks.

| Generation mode | Overworld states / block light | Nether states / block light | End states / block light |
| --- | ---: | ---: | ---: |
| Original independent test before these fixes | 8,221 / 8,954 | 16,029 / 28,756 | 0 / 0 |
| Independent rerun | 93 / 278 | 3,258 / 332 | 0 / 0 |
| Columns in every dimension | 5 / 0 | 0 / 0 | 0 / 0 |
| Serpentine in every dimension | 0 / 0 | 77 / 4 | 0 / 0 |
| Serpentine Overworld, columns in Nether and End | 0 / 0 | 0 / 0 | 0 / 0 |

The [control runs](worldgen-26.3-controls.jsonl) include all 24 chunks for
each of the three alternative modes, with up to four examples per channel in
absolute XYZ coordinates. Sky light matched in every run. The independent
rerun preserves the original single-chunk protocol. Its total fell from
24,250 to 3,351 state differences and from 37,710 to 610 block light
differences.

We also checked all 24 permutations of the four requests for chunk (0, 0)
on seed `-2026`. Three orders matched its Overworld states and three others
matched its Nether states. No order matched both. For this diagnostic, start
a fresh generator for each dimension and permutation, call
`generate_chunk_to_status` with `ChunkStatus::Features` for each position in
order, then call `generate_chunk` at (0, 0). Compare the result to the
original save. All six matching orders started with (−1, 0). In the
Overworld, (0, 1) had to precede (0, 0). In the Nether the reverse was true.

For each reported chunk, the probe creates a fresh generator using only the
seed and dimension. In grouped mode it stages the four requested chunks through
`Features` on that generator, retaining their writes, then completes the target
through `Full`. Both traversals visit X from low to high. Columns visit Z from
low to high. Serpentine reverses Z on alternate columns. The traversal options
belong to the comparison probe. They do not override the order of live player
requests.

The separate `--relight` pass supplies only the saved block states in the
3×3 neighborhood. The solver recomputes both channels without saved light
input. All 3,670,016 light values matched in that pass, including for the
independent run. This separates lighting errors from differences in the
generated terrain and neighboring light sources.

## Repeatability of the vanilla reference

We repeated seed `-2026` in a fresh directory with the same verified Java
server, level settings, freeze command and forced chunk rectangles. The
[two vanilla saves](worldgen-26.3-repeat.jsonl) differed at **28 of 917,504
block states**. All 1,835,008 light values matched. This comparison used
`reference_cells` on both sets of saved chunks, with no Ironleaf generation.

| Dimension | Chunk | State differences | Example at absolute XYZ |
| --- | --- | ---: | --- |
| Overworld | (0, 0) | 5 | Moss carpet became short grass at (14, −27, 0) |
| Nether | (0, 1) | 23 | Basalt became blackstone at (15, 4, 28) |

The other ten chunks matched. The five Overworld changes agree with the
column traversal. The two servers froze at game times 167 and 1. The saved
outputs alone cannot separate scheduling effects from startup timing.
A single deterministic output for these coordinates cannot equal both
saves. We retained the original hashes and comparisons throughout.

## Changes checked against the saves

- Seeding features in climate-source encounter order corrected ocean plants
  and lush caves. The generator also consumes the fixed-axis random draws
  for vegetation offsets and uses the configured geode wall distance.
- Nether columns follow slopes and stop at forbidden blocks. Glowstone grows
  outward from its first block. A cluster across the chunk boundary accounted
  for more than a thousand light differences in a single seed.
- Intersecting mineshafts now process structure references in hash-table order.
  Minecart rails and loot draws keep subsequent placements aligned. Portal
  terrain can extend into the neighboring chunk.
- Finalization updates fence connections, unsupported glow lichen, bubble
  columns and mushrooms. Lighting reads the neighboring connections as well.
- The End has sky light in 26.3. The Nether shares its height and has no sky
  light. The generator, streaming path and incremental light engine use
  dimension-specific settings. The legacy two-stage shuffle reproduced all
  20 observed End spike cap heights.

## Additional checks

An Overworld biome diagnostic covered 49,152 quart cells in the 32 chunks
surrounding the sampled area. One cell at block (0, −4, 12) on seed `-2026`
was equally close to lush caves and lukewarm ocean. The climate search keeps
the previous result on ties. Sampling each section with Z varying fastest
resolved the difference. All 49,152 cells matched on rerun.

A separate [desert check](worldgen-26.3-desert.jsonl) tested an existing Rust
fixture on seed `48`. We used the same isolated server settings, froze ticks,
requested `forceload add -640 -256` and `forceload add 80 64`, checked that
both chunks were loaded and saved at game time 106. These two Overworld
chunks are outside the 24-chunk comparison.

- The save had a fossil and no well at (−40, −16). The fossil uses the
  feature random stream for both layers, in local Y, X, Z order. The entire
  chunk matched after correcting those draws, including 64 bone blocks.
- The well at (5, 4) had archaeology blocks at (92, 72, 67) and (93, 71, 67).
  Selecting a single palette still advances the random stream. The
  [regression test](../crates/ironleaf-world/tests/parity_phase_b.rs)
  checks both locations and the loot table. Using the interpolated chunk
  surface level also corrected 68 sandstone blocks below the desert.
- The independent run at (5, 4) differed at four dead bushes. Staging (5, 6)
  through `Features` first on the same generator let the neighboring bush
  patch run before grass raised its starting height. All states then matched.
  Both chunks matched both light channels in every run, including relighting.

## Reference and capture

The owner approved the isolated run and confirmed EULA acceptance on December 12, 2026.
The [official server](https://piston-data.mojang.com/v1/objects/33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c/server.jar)
matched the [recorded release](INTEGRATED_WORLDGEN_REFERENCE.md) before
execution. The 62,294,556-byte JAR had SHA-1
`33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c` and SHA-256
`d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64`.
The server identified itself as 26.3. Both saves reported data version 5023,
vanilla brand and packs, default noise settings, structures enabled and bonus
chests disabled.

Each server ran in its own fresh temporary directory on loopback with a
whitelist, no players, no RCON or query, Java 25.0.5.1, a 2 GiB heap limit,
two active processors, and a 300-second timeout. Minecraft Services discovery
was unavailable. No player authentication was needed for local world generation.
No server files, world saves or game assets belong in the repository.

For a new approved run, use the pinned server with `level-type=minecraft:normal`,
`region-file-compression=deflate`, `view-distance=3`, `simulation-distance=3`,
`pause-when-empty-seconds=-1` and the indicated `level-seed`. After startup
and the initial save, run these commands on each console.

```text
tick freeze
seed
execute in minecraft:overworld run forceload add -16 0 15 31
execute in minecraft:the_nether run forceload add -16 0 15 31
execute in minecraft:the_end run forceload add -16 0 15 31
```

Early commands issued during startup failed and were repeated after startup.
Both servers confirmed the freeze, seed and four forced chunks per dimension.
We checked loading with `execute in <dimension> if loaded <x> 64 <z> run say loaded`
at (0, 0) and (−16, 16), checked `time query gametime`, then ran `save-all flush`
and `stop`. The reader checked all 96 distinct neighborhood chunks for full,
lit status after shutdown. The saved game times were 196 ticks for 12345 and
167 ticks for −2026. These are frozen server observations. Spawn generation
and startup ticks occurred before the freeze, so the results cannot certify
a zero-tick fixture or a particular internal generation order.

## Reproducing the comparison

Use Python 3.10+ and a trusted, stopped world directory for each seed.
From the repository root, build the probe and run the synthetic tests and
output digest checks. The digest checks regenerate Ironleaf output without
needing the original world saves.

```sh
cargo build --locked --jobs 2 -p ironleaf-world --example worldgen_sample --config profile.dev.opt-level=2
python3 -B -m unittest discover -s scratch/worldgen-reference -v
```

Set `WORLD_A` and `WORLD_B` to the two world roots containing `level.dat`.
The following loop emits one JSON object per chunk and retains the nonzero
result if any comparison differs.

```sh
status=0
for x in 0 -1; do
  for z in 0 1; do
    python3 -B scratch/worldgen-reference/compare_regions.py --relight \
      --batch -1 0 0 1 --serpentine overworld \
      --world 12345 "$WORLD_A" --world -2026 "$WORLD_B" --chunk "$x" "$z" ||
      { code=$?; [ "$code" = 1 ] || exit "$code"; status=1; }
  done
done
exit "$status"
```

For the independent control, omit the line with `--batch`. For the column
control, keep `--batch -1 0 0 1` and remove `--serpentine overworld`. For the
serpentine control, use `--batch -1 0 0 1 --serpentine overworld the_nether the_end`.
A batch uses inclusive chunk coordinates, must contain the sampled chunk and
is limited to 4×4 chunks. The three controls deliberately retain the same
seeds, coordinates, reference hashes, comparison rules and relighting checks.

Exit 0 means agreement for every requested cell, 1 means observed differences
and 2 means incomplete or refused input. A partial report cannot establish
agreement. The tool accepts one to four distinct worlds at a time and one
chunk coordinate per invocation. The optional `--program` selects a trusted
probe executable. Omitting `--relight` skips the separate neighborhood test.

The reader uses the [Anvil region frame layout](https://minecraft.wiki/w/Region_file_format)
and the observed 26.3 save fields. It checks the seed in
`data/minecraft/world_gen_settings.dat`, validates the sector table and reads
only the requested inline gzip, zlib or raw record. It rejects external
chunks, LZ4, overlapping sectors, oversized regions (512 MiB), incomplete
sections, malformed palettes and invalid light lengths. The existing
[bounded NBT decoder](../scratch/worldgen-reference/OFFLINE_NBT_CAPTURE.md)
limits decompression to 8 MiB and depth to 64.

State comparison uses the namespaced default identifier or a sorted property
list. Saved defaults appeared as strings or as strings under an empty compound
key in mixed palettes. Packed indices use whole values per 64-bit word, X
fastest, then Z, then Y. Even light indices use the low nibble. Missing block
light is zero. We treat missing sky layers in contiguous air above terrain
as 15 in sky-lit dimensions and other missing layers as zero. The sampled
ranges are −64 through 319 in the Overworld and 0 through 255 elsewhere.
Out-of-world packet padding, biomes, entities, structure metadata, additional
seeds and client behavior are outside this measurement.
