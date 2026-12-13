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

By default every allowlisted player starts at level 2. For separate administrator and player permissions, set `IRONLEAF_OPERATOR_UUIDS` to a comma-separated list of up to 128 hyphenated UUIDs already on the multiplayer allowlist. Listed players join at level 4 and everyone else joins at level 0. The host rejects empty, invalid or unlisted entries. Changes through `/op` and `/deop` last until the target disconnects. The original list applies again on reconnect. With `IRONLEAF_WORLD_MODE=overworld-multiplayer`, the worker validates operator membership during `--check-config`. The chat authority is read later when opening the world.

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

Set `IRONLEAF_CHAT_AUTHORITY_DER` to a file containing a trusted profile-signing **public** RSA key in PKCS#1 DER form, up to 1,024 bytes. Obtain the public key through the operator's trusted distribution process. The server reads it when opening the world. There is no automatic authority discovery or rotation.

The session certificate binds the UUID, expiry and encoded public key. Signed messages bind content, timestamp, salt, sender, session ID, index and acknowledged history. Session updates and signing use the existing `ring` dependency. The server permits five minutes of clock skew, tracks 20 history slots and limits outstanding signatures to 4,096 per recipient. Invalid signatures, replayed messages and impossible acknowledgements disconnect the sender. The signed command paths verify the `message` argument for `say`, private messages, emotes and team messages. Command replies still use system chat.

Without a configured authority the server accepts unsigned chat. It ignores session announcements and rejects signed messages that lack a verified session. Configure the authority before connecting clients that send signatures. This is separate from login authentication. The test fixtures contain only independently generated public keys and signatures. No private keys are included.

## World and session state

- Late joiners receive scoreboard definitions, display slots, scores and team memberships. Recipe preferences, selected advancement tab, tags and statistics are retained in memory for up to 128 disconnected players.
- The original advancement tree uses `ironleaf:welcome`, `ironleaf:excavation`, `ironleaf:builder`, `ironleaf:traveller` and `ironleaf:author`. Progress follows joining, breaking a block, placing a block, changing dimensions and signing a book. The roadmap's 1,866 definitions, 59 triggers and 87 custom statistics remain outside this implementation. Statistics currently cover play ticks, mined blocks and placed items.
- Scale-zero maps sample resident chunks one tile at a time. The server holds up to 256 maps. Map pixels, ID allocation, scoreboards, progress, templates and encounter bookkeeping are process-local. A restart can invalidate an old map or reuse its ID, and vault claims reset.
- Beacon menus accept one payment item and recheck range, pyramid and effects. Submerged conduits check their surrounding water and frame every 40 ticks. Jukebox discs use the existing small-container storage. Respawn anchors spend a charge only after locating a clear Nether spawn. Lodestone compasses use the item tracker component.
- Encounters use loaded areas. Raid activation uses a bell, a nearby villager and an omen. Patrols use a periodic spawn check. Trial spawners track a local group and cooldown. Vaults roll the existing loot tables with a per-player claim limit. Wave composition, despawn handling, patrol AI, rewards and timings still need comparison with external clients.
- Editor writes require a living creative operator near the matching block or minecart. Stationary command blocks store text without executing it. Command minecarts use the limited command dispatcher and the `command_blocks_work` rule. Structure saves support 32 named in-memory templates of up to 512 blocks each. Loads are unrotated, unmirrored and full integrity. Jigsaws can attach one named template. Entity queries return a limited projection. Unsolicited configuration acknowledgements disconnect the sender because the host does not initiate reconfiguration. Cookie, pack, debug, test and custom-action workflows remain limited or unsupported.

## Multiplayer ticks and saved regions

Players receive entity metadata immediately after joining, sometimes before the first simulation tick. A restored entity uses the same metadata layout as a newly spawned entity of its type. For example, a dropped item and an experience orb each end at index 8. Sending health at index 9 for either one can disconnect every joining client. A wandering trader shares trading state with a villager but has no profession fields.

In `overworld-multiplayer` mode the listener and chunk workers remain available while the world is empty. The last logout queues a save and pauses simulation until the next player enters Play. Time, weather, mobs, scheduled functions and the 100-tick autosave interval all pause. Status pings and login attempts cannot advance the world. The server drains outstanding writes on clean shutdown. An idle restart leaves an unchanged save alone.

With `IRONLEAF_REGION_SAVE_DIR` set, the first startup with a valid existing `region.ilrg` preserves the original bytes in `region.ilrg.safety` before starting the writer. This file takes up to 8 MiB plus the 21-byte header. Later launches check its checksum and leave it in place. This is one fixed recovery point on the same volume. It does not rotate or protect against loss of the volume. Keep both files private. A failed copy, an invalid safety file or an incomplete animal restore stops startup before Play. Inspect both files offline before deciding on recovery. The server never restores the copy automatically.

The first performance sample and subsequent active samples report `scheduler_hz` for the timer and `tps` for successful simulation ticks during occupied time. An idle interval has `paused=true`, `active_ticks=0` and `tps=0`. During play, check `max_gap_ms`, `max_tick_ms`, `pending` and `corrections` together. The target is 20 ticks per second, or 50 ms per tick.

The `saved_animals` count comes from the startup checkpoint. Each matching live identity, species and dimension contributes at most once to `matched_animals`. Normal gameplay can change these counts. Ordinary wild animals count toward the natural spawn cap, which scales up to ten per player at full coverage. Spawn attempts occur every 400 ticks. The cap never removes existing animals.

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
cargo test -p ironleaf-integration --features shared-snapshot-renderer --lib --jobs 2 -- checkpoint_preserves_join_metadata_for_each_entity_type --test-threads=1
cargo test -p ironleaf-playtest-host --features railway-playtest --lib --jobs 2 -- first_join_after_restart empty_multiplayer_pauses animal_samples_match --test-threads=1
cargo test -p ironleaf-playtest-host --lib --release --locked --jobs 2 -- streaming::benchmarks --ignored --test-threads=1 --nocapture
```

The TCP harness exercises compressed frames. The in-process tests exercise handler dispatch and world state. Neither verifies a full login or gameplay session with a stock external client.
