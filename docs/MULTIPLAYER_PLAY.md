# Multiplayer Play coverage

This describes the `overworld-multiplayer` path in `ironleaf-playtest-host`. The public roadmap counts a milestone only when its whole scope is covered. The three extensions in section 8 are still partial.

## Commands and permissions

The level-4 command tree has 46 root names including aliases and the upstream `schedule` command. The new paths in [the command definitions](../crates/ironleaf-host/src/commands/multiplayer.rs) drive parsing, the advertised graph and suggestions. The server checks the caller's level on execution.

| Minimum level | Added root names |
| --- | --- |
| 0 | `me`, `teammsg`, `tm` |
| 2 | `advancement`, `damage`, `particle`, `playsound`, `rotate`, `scoreboard`, `spectate`, `stopsound`, `tag`, `team`, `tellraw`, `title` |
| 3 | `kick`, `op`, `deop` |
| 4 | `save-all` |

By default every allowlisted player starts at level 2. For separate administrator and player permissions, set `IRONLEAF_OPERATOR_UUIDS` to a comma-separated list of up to 128 hyphenated UUIDs already on the multiplayer allowlist. Listed players join at level 4 and everyone else joins at level 0. The host rejects empty, invalid or unlisted entries. Changes through `/op` and `/deop` last until the target disconnects. The original list applies again on reconnect. With `IRONLEAF_WORLD_MODE=overworld-multiplayer`, the worker validates operator membership during `--check-config`. The same preflight checks the public report URL, the optional chat authority and the diagnostics flag. The launcher forwards these settings to the worker. Removing an account denies admission while preserving its saved progress for reinstatement.

A checkpoint holds up to 256 distinct player UUIDs across the active and offline rosters. A first join reserves a slot immediately. At capacity, the server refuses new identities before loading a player. Returning players can still use their own slots if the allowlist and online limit permit it. Disconnecting a player or removing them from the allowlist preserves their slot and inventory.

Rich text arguments currently display literal text. Player targets use the host's simple selectors or names. The particle command supports `angry_villager` and `dust`.

For a two-player smoke test, run these commands as a level-2 player. A late joiner should see the objective and team.

```text
/scoreboard objectives add rounds dummy
/scoreboard players set @s rounds 1
/scoreboard objectives setdisplay sidebar rounds
/team add explorers
/team join explorers @a
/team modify explorers friendlyFire false
/teammsg Ready?
/title @a title Round one
```

Objectives support `dummy`, `deathCount` and `playerKillCount`. Only dummy scores can be written directly. Limits are 64 objectives, 1,024 scores, 64 teams and 256 members per team. Friendly fire is checked on direct player attacks. Other damage sources and all team visibility rules still need coverage.

## Chat

Set `IRONLEAF_CHAT_AUTHORITY_DER` to a file containing a trusted profile-signing **public** RSA key in PKCS#1 DER form, up to 1,024 bytes. Obtain the public key through the operator's trusted distribution process. Use an absolute path to a regular file. The Railway launcher and worker validate the configured public key before opening the world. There is no automatic authority discovery or rotation.

The session certificate binds the UUID, expiry and encoded public key. Signed messages bind content, timestamp, salt, sender, session ID, index and acknowledged history. Session updates and signing use the existing `ring` dependency. The server permits five minutes of clock skew, tracks 20 history slots and limits outstanding signatures to 4,096 per recipient. Invalid signatures, replayed messages and impossible acknowledgements disconnect the sender. The signed command paths verify the `message` argument for `say`, private messages, emotes and team messages. Command replies still use system chat.

Without a configured authority the server accepts unsigned chat. It ignores session announcements and rejects signed messages that lack a verified session. Configure the authority before connecting clients that send signatures. This is separate from login authentication. The test fixtures contain only independently generated public keys and signatures. No private keys are included.

## World and session state

- Late joiners receive scoreboard definitions, display slots, scores and team memberships. Recipe preferences, selected advancement tab, tags and statistics are retained in memory for up to 128 disconnected players.
- The original advancement tree uses `ironleaf:welcome`, `ironleaf:excavation`, `ironleaf:builder`, `ironleaf:traveller` and `ironleaf:author`. Progress follows joining, breaking a block, placing a block, changing dimensions and signing a book. The roadmap's 1,866 definitions, 59 triggers and 87 custom statistics remain outside this implementation. Statistics currently cover play ticks, mined blocks and placed items.
- Scale-zero maps sample resident chunks one tile at a time. ILRG stores up to 256 surveys with fixed-size images, origin and dimension. New IDs start at 256 and stay allocated. IDs 0 through 255 belong to older builds that never saved their pixels. The server retains these items and explains missing survey data to the holder once per session. Copies share a survey and each holder has a separate marker. Scoreboards, progress, templates and encounter bookkeeping are process-local. Vault claims reset on restart.
- Beacon menus accept one payment item and recheck range, pyramid and effects. Each dimension remembers up to 256 paid selections during the session. A pulse suppresses effects that need missing layers. The next valid pulse restores them after repair, without another payment. Removing the beacon or explicitly clearing the selection forgets it. Existing effects expire on their normal timers. Submerged conduits check their surrounding water and frame every 40 ticks. Jukebox discs use the existing small-container storage. Respawn anchors spend a charge only after locating a clear Nether spawn. Lodestone compasses use the item tracker component.
- Encounters use loaded areas. Raid activation uses a bell, a nearby villager and an omen. Patrols use a periodic spawn check. Trial spawners track a local group and cooldown. Vaults roll the existing loot tables with a per-player claim limit. Wave composition, despawn handling, patrol AI, rewards and timings still need comparison with external clients.
- Editor writes require a living creative operator near the matching block or minecart. Stationary command blocks store text without executing it. Command minecarts use the limited command dispatcher and the `command_blocks_work` rule. Structure saves support 32 named in-memory templates of up to 512 blocks each. Loads are unrotated, unmirrored and full integrity. Jigsaws can attach one named template. Entity queries return a limited projection. Unsolicited configuration acknowledgements disconnect the sender because the host does not initiate reconfiguration. Cookie, pack, debug, test and custom-action workflows remain limited or unsupported.

## Multiplayer ticks and saved regions

ILRG v3 saves the current spawn position and dimension. New players enter there. Returning players keep their saved locations. A valid personal spawn still takes priority after death.

Two optional sections share the checkpoint checksum and its existing size limit. `ILM1` holds surveys. `ILS1` adds at most 8 KiB for difficulty, the difficulty lock, typed game rules and each player's mode and remaining absorption. The player entries follow the saved UUID order. Loading a save without those settings uses the configured world defaults, Survival and the active effect's original allowance. An explicit zero keeps spent hearts spent. Earlier servers reject extended saves, so preserve a compatible independent backup before upgrading. Never test an older server against the active save.

The separate Anvil player adapter round-trips Ironleaf's mode and unspent absorption under `ironleaf:gameplay`. It preserves unrelated tags, including `playerGameType`. A missing Ironleaf field remains distinguishable from zero absorption. Multiplayer uses the region checkpoint for world settings and map data.

The `ILG1` marker in `ILS1` identifies the terrain decoration order. Four adjacent source chunks decorate in a fixed order. Each destination collects all nine sources that can reach it. Their bounded caches can be discarded and rebuilt. Before lighting, the generator checks the ground under grass and flowers and removes orphaned halves of tall plants. Player edits, including intentional air, apply after terrain generation. Older saves contain edits over a seed and cannot reproduce the original order in which players visited untouched terrain. Unedited vegetation and deposits can therefore change on first upgrade. The server refuses an unknown terrain marker.

All 59 recognized rules round-trip. `GameRuleMap::has_runtime_effect` lists the 30 with gameplay consumers. A command warns when a rule is stored only. The following distinctions matter when testing changes.

- `spawn_mobs` gates natural spawning. Peaceful and `spawn_monsters=false` suppress new natural monsters while ordinary animals stay eligible. Only active local creatures count toward the animal cap. Dormant herds still occupy saved entity slots.
- `pvp=false` rejects melee hits between players before charging an attack delay or wearing down equipment. An out-of-reach swing also leaves both inventories unchanged. Player and mob hits share a ten-tick immunity window. A valid shield block can still use shield durability.
- `fall_damage=false` prevents landing damage. With the rule enabled, water and remaining absorption can protect a Survival player even when the fall crosses a chunk boundary. Health and absorption come from the same player record that is saved on logout.
- `block_drops` controls mined and support-loss loot. `mob_drops` controls mob loot. Neither setting deletes items already on the ground.
- `allow_entering_nether_using_portals` controls entry and leaves a return route. `players_nether_portal_default_delay` and `players_nether_portal_creative_delay` count contact ticks. A zero delay allows travel on first contact.
- Time freeze and resume change `advance_time`. Changing a rule takes effect through the same runtime used to restore it.

Each remote player spawn is followed immediately by one metadata packet with the current pose, shared flags, active hand, main arm and skin settings. This also applies after respawn and dimension changes. Further pose and flag updates are sent only when they change. Players receive entity metadata immediately after joining, sometimes before the first simulation tick. A restored entity uses the same metadata layout as a newly spawned entity of its type. For example, a dropped item and an experience orb each end at index 8. Sending health at index 9 for either one can disconnect every joining client. A wandering trader shares trading state with a villager but has no profession fields.

`--check-config` validates settings without opening a socket or reading a save. The persistent listener reports counts of allowlisted players at each initial permission level. Each connection has its own 86,400-second limit starting at accept. The short-worker selector does not change this limit. The shell reports its actual process limits separately. For mode-specific limits and qualification see the [launcher guide](../deploy/railway-original/README.md).

In `overworld-multiplayer` mode the listener and chunk workers remain available while the world is empty. The last logout queues a save and pauses simulation until the next player enters Play. Time, weather, mobs, scheduled functions and the 100-tick autosave interval all pause. Status pings and login attempts cannot advance the world. The server drains outstanding writes on clean shutdown. An idle restart leaves an unchanged save alone.

With `IRONLEAF_REGION_SAVE_DIR` set, the first startup with a valid existing `region.ilrg` preserves the original bytes in `region.ilrg.safety` before starting the writer. This file takes up to 8 MiB plus the 21-byte header. Later launches check its checksum and leave it in place. This is one fixed recovery point on the same volume. It does not rotate or protect against loss of the volume. Keep both files private. A failed copy, an invalid safety file or an incomplete animal restore stops startup before Play. Inspect both files offline before deciding on recovery. The server never restores the copy automatically.

The first performance sample and subsequent active samples report `scheduler_hz` for the timer and `tps` for successful simulation ticks during occupied time. An idle interval has `paused=true`, `active_ticks=0` and `tps=0`. During play, check `max_gap_ms`, `max_tick_ms`, `pending` and `corrections` together. The target is 20 ticks per second, or 50 ms per tick.

When a player steps down past a full block, the first position below its top may overlap its lip by up to 1/16 block. The player must cross from above, move away from the edge and descend by at most one block per move. This also covers a player still airborne from the previous step. `edge_descents` counts accepted departures. When the player collides with a solid block, the server resends that block to the affected player if the client already received its chunk. `block_corrections` and `downhill_corrections` are overlapping subsets of `corrections`. These aggregate counts omit names and coordinates.

The server protects the simulation area around each distinct viewer center and announces the effective distance when it changes. It reserves 75 slots for spawn and arrivals, then chooses the largest radius up to 10 that fits one square per center. Players in the same chunk share a square. At a view distance of 12, even the smallest budget accommodates two 10-chunk simulation radii. At 64 separate centers the radius is 1 with 1,024 slots and 3 with 4,096 slots. The server treats missing terrain as unavailable until installation. A distant chunk can stay visible on the client after leaving server memory.

Random ticks follow a 3×3 area around each living, nonspectating player. Overlapping areas share one set of samples. The limit is 16,384 samples per dimension per tick. Unloaded block timers wait for resident terrain.

World spawn and its lighting neighbors use at most 25 additional slots. When a respawn needs more terrain, the streaming worker prepares it while the player remains dead. The server waits for the first batch and its lighting neighbors before spending an anchor charge or sending the respawn. Duplicate requests share one pending operation per session. Leaving cancels the request. The log counts completed `respawns` and queued `cold_respawns` separately. The two counts can fall in different samples. `max_respawn_ms` measures the final synchronous work after terrain is ready.

During a dimension change, the server sends the destination chunk immediately if its lighting neighbors are ready. Otherwise it queues the center first and lets the terrain worker fill in missing neighbors. The first batch in the new dimension does not wait for an acknowledgement from the old dimension. Locating a portal, loading the target block and initializing a dimension for the first time can still take synchronous work.

### Terrain capacity and delivery

At process startup the streaming host reports `logical_cpus`, `memory_bytes`, `terrain_workers`, `chunks_per_dimension` and `frame_workers`. It reads CPU availability, including affinity and Linux quotas, and looks for the tightest visible Linux cgroup memory limit and physical RAM. Unknown memory limits keep the smaller two-worker, 1,024-chunk settings. Changes in container limits take effect on restart. No extra server replicas or world copies are involved.

| Available logical CPUs | Memory limit (decimal GB) | Maximum Overworld generators | Helpers per active generator | Resident chunks per dimension | Packet workers |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 8 | 2 | 0 | 1,024 | 0 |
| 4 | 16 | 2 | 1 | 3,072 | 1 |
| 8 | 12 | 3 | 1 | 3,072 | 1 |
| 16 | 16 | 6 | 1 | 3,072 | 2 |
| 24 | 24 | 10 | 1 | 4,096 | 2 |

While chunks arrive, the streaming task yields to other tasks between productive passes. It can retry immediately at most twice, and only if those passes have used less than 5 ms in total. When no work succeeds it waits for the normal poll timer. The host creates terrain threads as work arrives. One Overworld view at radius 8–12 can split across a grid when the entire lighting border and reserves fit. Moving replaces its work list of at most 729 unique positions. For multiple centers the scheduler routes requests to the nearest selected center. If every lighting area is disjoint and the resident budget fits all of them with 75 chunks to spare, each center gets an independent share of the workers and a work list of at most 729 positions. Larger groups and partially overlapping views keep individual requests. Overlapping views share work. Results return in round-robin order. Each generator can keep up to 128 hot chunks, 48 MiB of packed runs and 16 MiB of decoration data, plus metadata and working memory.

A generator can reuse immutable inputs from another view. Overlapping generation work uses up to 192 shared columns at a single split, or 1,156 across a wide grid. Each entry can store up to 4,096 runs, 512 fluid updates, one biome grid and one carve mask. The cache verifies the full coordinates, padded biomes and cave mask. Columns with structure density adjustments bypass it. Feature placement can reuse a result when all nine input columns and all earlier writes in the group have the same identity, and the source has no structure starts. The cache holds weak references so eviction can reclaim those inputs and results. Caches are bounded and stay available for reuse when the server goes idle.

The server sends chunks in request order. It waits for the first acknowledgement after joining or respawning. At view radius eight or more, clients requesting 16 chunks per batch with a drained outbound queue can have up to four batches in flight. They share a 1 MiB budget for compressed chunk frames. A single larger frame can travel alone. Smaller rates return to one batch at a time. Each valid acknowledgement retires one outstanding batch. A dimension change resets the window.

Each generator can have 18 requested terrain chunks outstanding and at most 36 independent preparation tasks. On hosts reporting at least four logical CPUs, one reusable helper per active Overworld generator can work on noise, surface and carving tasks. If a helper cannot start, its generator does that work itself. A full set of 36 preparations can hold 13.5 MiB of block data plus masks, metadata and scratch buffers per generator. The generator decides structure placement, biome ties, carving masks and decoration in order. The world thread installs completed chunks, applies saved edits and advances lighting. For eligible Overworld chunks the generator prepares light levels and sky source heights from one scan. The world thread rechecks the block version, storage and neighbors, then propagates light across every face. Changes, missing sections and outstanding light updates can force full recalculation. In each 5 ms poll the server serves dimensions, respawns and outgoing packets, and can spend spare time on up to 24 extra terrain or lighting polls. Extra polls reserve 2 ms for a potential light initialization and propagation. A slice checks elapsed time every 256 queue entries and can overrun the target.

An Overworld router can reuse coarse noise samples on shared chunk edges. It keeps up to 2,048 strips of 245 floats per field. The five fields together use about 10 MiB per router. Each lookup checks both coordinates and orientation. A collision or a busy lock leads to fresh sampling. Only aligned terrain with the expected density graph and no blending uses this path. The generator applies any local structure density after interpolation. Above both the last possible solid and the aquifer range, the generator fills air. It preserves the full density evaluator for callers that need numerical density values. Grid sampling shares vertical noise calculations across columns and skips the unused upper part of underground branches.

For Overworld biome selection, the generator searches the climate tree once per quart column for the nearest entry in each depth interval. This adds one byte per tree node and up to four candidates per column. Sampling preserves the original traversal order and the previous entry wins ties. If a horizontal climate input changes with height or the tree has more than four depth intervals, selection uses the full tree. Lighting stops scanning when all columns are occluded and checks section palettes for emitters before expanding packed blocks.

The Overworld generator shares up to 128 stronghold locations across its workers. It computes the climate state needed to break biome ties in the original search order at startup. During chunk generation and searches with `/locate` or an Eye of Ender, the server resolves only the sites that could affect the result and caches their locations. A first lookup can take longer than a repeat lookup. Asking the structure planner for the full list resolves all remaining sites.

The ignored `profile_unexplored` release test starts each trial with empty caches at chunk (400, −312), seed 0. It generates 625 decorated chunks in row order and checks the original block, biome and fluid-update fingerprint. The wall time includes fingerprinting. Individual chunk timings exclude fingerprinting and include work for missing neighbors. The separate `stream_full_cold_view` test measures the time after admission to queue the full view with simulation, lighting, edits and compression enabled. Its starting area is already loaded. The third test, `stream_unexplored_view`, starts before a teleport to chunk (412, −300). It checks that the destination and lighting border start unloaded, then times the first, ninth, 201st and 625th queued chunks. Completion requires the entire requested 25×25 square, all 104 lighting neighbors and no pending light work. The benchmark runs ticks, immediately acknowledges batches and sleeps 1 ms between polls. It reports first and last installation times, polls ending with lighting pending, and wall time spent polling, ticking and sleeping. It also reports total compressed chunk bytes, time spent retrieving or encoding frames on the world thread and hits on prepared frames. Background terrain generation overlaps those intervals. All three tests run in CI. The [socket benchmarks](SERVER_BENCHMARKS.md) also check full client receipt, final batch acknowledgement and movement across shared and distant regions. Loopback excludes rendering and public network latency.

Once the Railway listener opens, the server prepares one Overworld view in memory during idle time. It uses the sole saved player's Overworld position when available, otherwise Overworld spawn. This runs once per start, uses the same worker limits and bounded frame cache, and stops for a login. It can consume CPU and memory while the server is empty. No player is simulated and no checkpoint is requested. A player joining early or elsewhere can still encounter cold generation. The release benchmark reports preparation time separately from server-side queueing of 9, 201 and 625 chunks, with a simulated 75 ms acknowledgement delay per batch. Client rendering, authentication and socket throughput are outside that measurement.

Each worker validates dense terrain and packs the sections in a private store with room for one chunk. Synchronous generation uses the same path. The initial editor window shares packed chunks with the dimension until either side writes. External snapshots still pass through full validation. The main thread rechecks the destination before accepting the result. If the chunk has already loaded, the late result is discarded. Saved edits are replayed before lighting is applied. Overworld workers can also compute interior light for contiguous columns if the host reports at least four logical CPUs or the terrain budget exceeds two workers. Each result has at most 26 sky and 26 block layers of 2 KiB each. The world thread checks the exact packed column after edit replay and propagates both ways across each live border. Sparse columns, intervening edits and pending light changes use the ordinary solver.

On hosts with at least four logical CPUs, one thread can compress packets for settled Overworld neighborhoods while the host serves players. If at least four CPUs remain after the maximum number of terrain workers and helpers, a second encoder can start when the first is busy. The two encoders share a limit of 16 pending jobs, including results awaiting collection. Each dimension's packet cache follows the resident chunk limit of 1,024 to 4,096 entries. Encoded payloads share a 64 MiB budget per dimension. Each frame can use at most 64 KiB of that budget. Older entries expire individually. The owner checks block, biome and lighting versions on both direct and background cache hits. Chunks with separate block-entity records bypass the cache. A packet submitted less than 1 ms ago can yield its turn without blocking other players. The host can encode directly when the queue is full, a result is stale, the chunk has a block entity or an encoder is unavailable.

For streamed terrain the zlib encoder searches up to eight previous matches per position and keeps the full 32 KiB history. It retries the usual 32-match search on a frame size error. Long runs use RFC 1951 symbol 285 for length 258. Player movement packets are grouped once per dimension in entity order. Each viewer receives the same bytes with its own updates omitted. Small mob movements, rotations and swings can reuse up to 1,024 spare 32-byte buffers per connection. Socket writes combine whole small frames up to 4 KiB. Every queued packet counts toward the 1,024-frame limit, even in a group. If a mandatory update would exceed the limit, the server stops accepting packets for that connection and tries to send a disconnect reason. This keeps later movement deltas from referring to a missed update.

Socket sessions use the same `WorldRuntime` for live terrain, player changes and saved edits. Crossing a 32-chunk region boundary moves the player between shards without generating a second terrain window. The tick thread steps player-only shards in order. Empty socket shards release their player lists. The standalone coordinator can still process independent regions with local editors or mobs in parallel.

Live block changes update the affected entries in the editor's saved delta maps. Each batch checks capacity and validates resident writes before publishing. Unchanged chunks retain their original maps, including player edits outside the current window.

The 15-second performance sample counts successful game ticks lasting at least 50 ms in `ticks_ge_50ms`. The three `slow_tick_*_us` fields describe the **same slowest completed tick**, in microseconds. `prepare` covers inputs and vitals, `simulate` covers the world coordinator, and `sync` covers events, player and entity updates and outgoing packets. These fields exclude time waiting for the scheduler and separate terrain polls. Compare them with `max_gap_ms`, `tick_errors` and `stream_ms`.

### Animal population and capacity

The performance log compares `saved_animals` from startup against live identities. Each animal with the same UUID, species and dimension contributes at most once to `matched_animals`. Compare these counts before and after travel. Normal gameplay can change them. A higher current count can include new births and wild spawns.

Each dimension has 512 slots for non-player entities. The server applies two extra limits to natural spawning, including every member of a pack.

| Condition | Effect |
| --- | --- |
| 10 ordinary animals and 70 monsters per full 17×17 area | Count the union of lit, active spawning chunks once for global caps. Nearby players also have individual caps. Ordinary animal attempts occur every 400 ticks. |
| 256 creatures in the dimension | New natural creature spawns pause. Distant, named and tamed animals count here even when exempt from local caps. Other categories can still spawn. |
| 448 occupied non-player slots | All natural packs pause, leaving 64 slots for other gameplay. |

The last two thresholds are Ironleaf capacity policies. They never remove animals or reject an existing herd during loading. Capacity becomes available again when counts fall. Breeding, direct summons, encounters, projectiles and loot can use the remaining space. A dimension already at 512 may still queue earned rewards. The separate queue holds up to 512 item and XP records. Voluntary throws still require immediate space. A fresh End arena waits until there is room for all ten crystals and the dragon.

In multiplayer, ordinary mob and mount ticks require loaded terrain inside at least one viewer’s simulation area. Cached outer terrain and the reserved spawn area alone do not wake animals. A second viewer can keep the same herd active. Dormant animals retain their slots and identities. Distance despawn rules for temporary mobs still apply.

| Performance field | Meaning |
| --- | --- |
| `overworld_dormant_animals` | Current Overworld animals outside loaded simulation terrain |
| `overworld_natural_slots` | Space below the 448 threshold |
| `overworld_creature_slots` | Space below both thresholds, before local caps, terrain and game rules |
| `overworld_pending_loot` | Earned item and XP records waiting for active space |

For a disposable test, run the two simulation regressions and the three runtime checks with the locked workspace. The full checkpoint test opens two generations with 512 animals and 512 queued rewards in each dimension. It compares animal identities, health, positions, names, horse equipment and reward totals.

```sh
cargo test --locked --jobs 2 -p ironleaf-sim --lib -- exploration_stops natural_packs
cargo test --locked --jobs 2 -p ironleaf-integration --lib phase6
```

Only new natural spawns use the revised limits. Cached chunks outside active spawning windows no longer contribute. A spawn pass samples up to 32 heights per player in separate columns (288 probes total), including underground spaces. Each pack attempt shares a group limit across retries at the same anchor. This is a bounded approximation of natural spawning. There is no population cleanup on load.

### Mob movement, sounds and damage

Full skylight can ignite susceptible mobs in daytime. The fire timer now reaches its damage interval every 20 ticks. Shade prevents ignition, water extinguishes fire, and fire-immune species are excluded. Spiders use local brightness. Drowned can pursue swimmers vertically, ignore dry targets by day, look for nearby water while idle and pursue dry targets at night. The short shoreline search, day boundaries and trident selection remain approximations.

For ordinary mob deaths, observers receive entity event 3. Removal follows 20 ticks later. This only retains the visible body on the client. Saves, loot and simulation use the immediate death. A despawn, replacement ID or dimension change does not wait for the animation. A congested connection can skip optional animation frames.

On dry ground, walkers alternate short walks and rests. Pursuit adds less horizontal acceleration on the ground and still less while airborne. The steering change leaves player-controlled riding, jumps, knockback and water drag independent. Tests measure sustained movement on a flat surface. Terrain, movement effects and collisions change the observed speed.

The server requests sounds by name from the connected client. Listeners within 16 blocks in the same dimension can receive calls, footsteps, swimming sounds, attacks, hurts and deaths. Hostile and friendly creatures use their respective volume controls. Silent mobs, unloaded terrain and backed-up connections are excluded. Steps depend on distance traveled. Limits on calls and steps are independent of combat warnings. `mob_sounds` counts queued packets across listeners. A packet count cannot establish that the user's client played a sound.

The sound routing uses names checked against the [Java 26.3 sound event registry](https://github.com/misode/mcmeta/blob/26.3-registries/sound_event/data.json). The client supplies the audio. Some species share a voice or have no idle call. This covers common interactions and does not reproduce every material, age, equipment or voice variant.

One runtime now applies regeneration, hunger, drowning and combat damage for each connected player. A fresh absorption effect grants its allowance. A stronger effect adds the increase in capacity. Extending its duration leaves spent hearts spent. Milk, expiry and death clear the remaining hearts. Respiration can delay air loss without refilling the air supply.

Player hit immunity counts down once per simulation tick. The host resolves a recorded hit against equipment, effects, absorption and death protection before sending health changes. Healing alone never creates a hit. Mob explosions check cover before block destruction. `entity_hits` counts hits that reduced player health, excluding fully absorbed damage. Tests cover repeated melee and ranged hits, the creeper warning and damage sequence, shields, armor, creative immunity and totem use.

### One-time recovery of animals that fell through unloaded terrain

This operation requires maintainer approval. Leave `IRONLEAF_RECOVER_FALLEN_FROM` unset during normal operation. For a confirmed incident in a persistent multiplayer world, set it for one startup to the positive decimal generation of the existing V3 safety copy. Remove the override after that deployment. The worker checks the active save under the writer lock before listening. It requires an older checkpoint with the same seed, no later world time and matching saved player identities.

Only stationary, airborne Overworld land animals near the world floor with a fatal fall of at least 96 blocks qualify. The path must pass through at least eight unedited solid layers. The worker skips ambiguous identities, riders and animals that have moved since the copy. A missing animal keeps its saved identity and attributes. An animal still stranded at the same coordinates keeps its current attributes. The worker searches for dry, unobstructed natural ground within 48 horizontal blocks, checking up to 64 candidates and loading at most 128 new chunks. It never replaces the world, deletes an animal or changes a block to make space.

Check the `animal_recovery` log for confirmed cases, missing animals restored, stranded animals moved and cases skipped. A successful repair advances the active generation and keeps the original safety copy. The small `.ironleaf-animal-recovery` receipt is synced before the atomic save replacement to prevent a second application. If startup stops between these writes, inspect the receipt and active generation offline before taking any further action. Keep the receipt with the save.

## Reproducible checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline --locked --jobs 2 -- -D warnings
cargo test --workspace --no-run --offline --locked --jobs 2
cargo test -p ironleaf-java --lib --jobs 2 -- --test-threads=2
cargo test -p ironleaf-host --lib --jobs 2 commands::
cargo test -p ironleaf-integration --features shared-snapshot-renderer --lib --jobs 2 -- world_runtime::interactive_blocks:: world_runtime::encounters:: --test-threads=2
cargo test -p ironleaf-playtest-host --lib --jobs 2 -- multiplayer_progress_ track_a_ railway_config:: --test-threads=2
cargo test -p ironleaf-playtest-host --test track_a_play_parity --jobs 2 -- --test-threads=2
cargo test -p ironleaf-storage --lib --jobs 2 -- safety_copy --test-threads=2
cargo test -p ironleaf-storage --lib --jobs 2 -- recovery_fence --test-threads=1
cargo test -p ironleaf-world --lib --jobs 2 -- moving_views_keep --test-threads=1
cargo test -p ironleaf-playtest-host --features railway-playtest --lib --jobs 2 -- phase2:: phase3:: phase4:: phase5:: revocation_preserves --test-threads=2
cargo test -p ironleaf-playtest-host --features railway-playtest --test launcher_mode --jobs 2
cargo test --release -p ironleaf-playtest-host --features railway-playtest --lib --jobs 2 -- simulation_separate_views simulation_overlap_views stream_full_ sprint_two_clients --ignored --nocapture --test-threads=1
cargo test -p ironleaf-sim --lib --jobs 2 -- idle_walkers_avoid a_dense_restart --test-threads=1
cargo test -p ironleaf-sim --lib --jobs 2 -- dry_walkers mob_blast free_horse --test-threads=1
cargo test -p ironleaf-playtest-host --lib --jobs 2 -- multiplayer_server::mob_sounds multiplayer_server::tests::mob_ cold_respawn streaming_migrations --test-threads=1
cargo test -p ironleaf-playtest-host --lib --jobs 2 -- descending_grass_edges fall_recovery_requires animal_recovery_requires --test-threads=1
cargo test -p ironleaf-integration --features shared-snapshot-renderer --lib --jobs 2 -- checkpoint_preserves_join_metadata_for_each_entity_type --test-threads=1
cargo test -p ironleaf-playtest-host --features railway-playtest --lib --jobs 2 -- first_join_after_restart empty_multiplayer_pauses animal_samples_match --test-threads=1
cargo test -p ironleaf-integration --locked --jobs 2 --example check_backup
cargo test -p ironleaf-playtest-host --features railway-playtest --locked --jobs 2 --lib -- phase7::
cargo test -p ironleaf-playtest-host --lib --release --locked --jobs 2 -- streaming::benchmarks --ignored --test-threads=1 --nocapture
```

The TCP harness exercises compressed frames. The in-process tests exercise handler dispatch and world state. Neither verifies a full login or gameplay session with a stock external client.
