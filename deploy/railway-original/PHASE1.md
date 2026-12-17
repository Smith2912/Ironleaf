# Persistent multiplayer release checks

Use this procedure for the `overworld-multiplayer` worker with region persistence.
Leave staging on its last qualified commit while a change is under review. Keep
the world seed, attached volume, saved players and animal records in place.
This change requires no new variables, data cleanup, reseeding or automatic recovery.

## Before changing the pin

1. Record the current successful deployment SHA, mounted volume, checkpoint generation,
   player count and animal counts by dimension. Check the server for an outstanding
   or failed save. Wait for a confirmed commit before taking a backup.
2. Confirm that the fixed safety file is valid. It shares the world volume. Obtain
   approval for backup cost and retention before creating an independent copy.
   Record the backup ID, time, source generation, and expiry privately. Never test
   recovery by swapping out the service's live volume.
3. On a private isolated host, check an exported v3 checkpoint against the expected
   seed, generation and number of creatures. Use the same version of the source
   that is being qualified. The checker reads only stdin and writes no world files.

```sh
cargo run --locked --jobs 2 -p ironleaf-integration --example check_backup -- \
  "$EXPECTED_SEED" "$EXPECTED_GENERATION" "$EXPECTED_ANIMALS" < "$EXPORTED_ILRG"
```

The checker verifies the frame and CRC, restores and re-encodes twice in memory,
and compares player inventories, cursors, ender chests, XP, personal spawns, modes,
remaining absorption, world settings, world spawn, maps, terrain deltas, storage
and player locations, health and food. In each dimension it checks unique creature
identities, species, positions, health, names, ownership and mount equipment.
Two dimensions can independently allocate the same UUID. A repeat within one
dimension fails verification. The checker also compares the ordered item and
XP records, including queued rewards and stored item data. Legacy ground
stacks can add records on the first upgrade. The second reopen checks the
upgraded records. Opening a save does not build a new End arena during this
check. The checker prints aggregate counts only.
For legacy saves it checks the upgraded settings on the second reopen. Unedited
terrain was never stored, so verify the areas around known builds separately.
The expected animal count uses the server's Creature category.

For the storage drill, start a disposable instance with a private **copy** of the
restored folder and the same seed. Disable player access to that instance. Compare
startup generation, saved players, animal counts and identities. Verify known builds
and inventories, make a small reversible change on that copy, stop cleanly and
reopen it twice. Verify the newer generation and the change. Check the source copy
has stayed byte-identical. A successful fixture test does not establish that a
provider backup is recoverable. Record a pending drill if the provider only offers
an in-place restore.

## Qualify and promote

A human opens the pull request. PR CI includes the pinned OpenSSL bootstrap,
a native admission test and the failed-save shutdown test. Both filters must
select one real test. After merge, obtain the full commit ID of the main push.

```sh
python3 -B deploy/railway-original/qualified_source.py "$MAIN_SHA"
```

The read-only check uses an authenticated GitHub CLI. It verifies the latest push
runs and exact successful job attempts for CI and Linux qualification on that SHA.
CI must include the workspace check, both integration renderer settings and both
Railway native jobs (Rust 1.89.0 and 1.99.0). The separate Linux `qualify` job
must also pass. Re-run the entire affected workflow if a partial retry leaves
required jobs outside the latest attempt. Older builds without those jobs
cannot qualify for a new pin through this checker.
Missing, incomplete, skipped, failed or mismatched evidence produces a nonzero exit
and no source pin. Dispatch and pull request runs cannot authorize a main push.

With maintainer approval, stage only the returned repository, branch and
`commitSha` on the target service. Keep the pin explicit. Review the staged diff
and check for any other pending changes in the environment. Stop if the SHA,
volume, seed or settings differ unexpectedly. Recheck qualification just before
applying the change. Compare the active source pin and the **successful
deployment's commit** with the approved SHA. Use the deployment's reported SHA
as the second argument here.

```sh
python3 -B deploy/railway-original/qualified_source.py "$MAIN_SHA" --running-sha "$DEPLOYED_SHA"
```

This procedure requires an operator to apply the pin. It does not grant write
access to CI. Exercise the refusal and promotion paths on a disposable service
before any live promotion. Confirm startup and animal counts, then verify a
durable save after a player rejoins. Keep final release approval separate.

## What to watch

- `Ironleaf persistence=failed` includes the rejected generation and validation
  error. The last durable generation and byte count stay visible. An enqueue or
  a call to flush cannot clear the failure. A successful newer commit reports
  `recovered`. A fatal storage error stops the writer.
- `stalled` indicates an outstanding write for at least 30 seconds. An idle world
  with no outstanding write does not trigger the alert. Write time includes
  encoding, file sync, replacement and directory sync on Linux.
- `save_capacity_warning` includes per-dimension edit counts, estimated bytes and
  refused changes. Keep the last good file. Investigate capacity before allowing
  more world growth. Never discard edits to air to reduce the count.
- The multiplayer supervisor requests a final save by marker. Its normal wait
  is about ten seconds, followed by up to one second of termination grace on
  timeout. Both Railway configs request a 15-second drain. Verify the effective
  platform setting and measured write latency before rollout. Exit 124 means
  timeout. Exit 78 includes marker and setup failures. Other worker failures
  retain their status. Only a successful worker exit confirms a clean stop.

## Review matrix

| Finding | Invariant | Regression coverage |
| --- | --- | --- |
| #01 | Snapshot owned menu inputs once on a player copy. Exclude previews and shared slots. | Tick 100, normal logout, full inventory, cursor, smithing and component data |
| #02 | A failed or timed-out stop cannot report success. | Healthy, delayed, failed, unavailable marker, ignored termination and last valid checkpoint |
| #03 | Keep an independent recovery point. | Isolated copy with 216 animals, three dimensions, a rejected write, a successful retry and two restarts. Verify the actual export separately. |
| #06 | Promote an exact successful main push. | Failed and pending runs, wrong SHA, source and job attempts, matching and mismatching deployment |
| #19 | Use the configured kit for new UUIDs and only that UUID's record for returning players. | Two record orders, two restarts, third player, preferred chunk, tools, armor, cursor, ledger and ender chest |
| #20 | Only the runtime transfers the live inventory on death. | Fall, mob and PvP with both inventory policies, chest, consumed items and equipped armor across two reloads |
| #21 | Reject excess edit growth before mutation. | 262,143 through 262,145 positions, multi-block commands, air, separate byte limit and unrelated inventory progress |
| #22 | Write each item as one v3 entity. Match old ground entries at most once. | 255, 256, 257 and 512 stacks per dimension, wear, enchantments, different tools in one block, split legacy counts and two reloads |
| #23 | Expose a rejection even between flushes. | Tick rejection, unchanged previous bytes, an idle server, a stalled write and recovery after a later commit |
| #24 | Keep the active limit and avoid displacing animals. | 0, 511 and 512 active entities, queued loot and XP, refusal at full overflow, forced menu close, full inventory and components |
| #25 | Only replace eligible blocks. Preserve water in supported placements. | Wet and dry chests, stairs and slabs, both hands, source water, nine emeralds and intentional breaking |
| #26 | A bucket transaction uses the selected hand and hit face. | Both hands, all six faces, both game modes, water, lava, empty buckets, full inventory, ray hits and Nether evaporation |

## Reproduce the checks

From the repository root, run the workspace tests, example tests and supervisor
checks. All save fixtures use disposable directories.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --jobs 2 -- -D warnings
cargo test --locked --workspace --jobs 2 -- --test-threads=2
cargo test --locked --workspace --examples --jobs 2 -- --test-threads=2
python3 -B -m unittest discover -s deploy/railway-original/tests -v
```

With the OpenSSL 3.5.9 environment from the
[Linux qualification workflow](../../.github/workflows/ironleaf-alpha-qualification.yml),
exercise the host cases that require the Railway feature. These include the
three-dimension recovery drill, the tick monitor and the final-save failure.

```sh
cargo test --locked --jobs 2 -p ironleaf-playtest-host --features railway-playtest --lib -- \
  multiplayer_server::tests::mining::phase1:: \
  multiplayer_server::tests::multiplayer_shutdown_reports_failed_save_and_keeps_last_checkpoint \
  --test-threads=2
```

Run the isolated admission cases in the order given in the qualification
workflow. Keep saves and logs private.

## Limits and compatibility

- V1 and V2 imports retain their original player UUIDs. New saves still use ILRG
  v3. The legacy ground list is an import path. A matched entity carries the
  richer item data. Old redundant lists cannot prove the origin of an unmatched
  stack. Keep it once and do not attempt retroactive inventory corrections.
  Different explicit wear values identify distinct tools. A legacy count
  larger than the item's stack size is split into bounded stacks. Restore
  fails if those stacks cannot fit.
- Each dimension permits 512 active non-player entities and 512 pending reward
  slots. Open menus reserve part of the pending space. Pending items and XP use
  ordinary v3 records, do not tick or expire in the queue, and activate in order
  as simulation slots become free. Voluntary throws require active room. If a
  death cannot transfer the entire inventory and XP, they stay with the player.
  If both limits are exhausted, the server can still miss incidental simulation
  drops such as newly laid eggs. An older server can mishandle more than 512
  records. Test rollback against a copy before switching any writer.
- The codec still enforces 262,144 edits per dimension and an 8 MiB payload for
  the entire checkpoint. Admission accounts for the last confirmed size, new
  16-byte positions and block data, leaving 512 KiB of headroom for other
  changes. This estimate cannot predict all future growth in players, entities
  and scheduled ticks. The writer remains the final bound and reports rejection.
- To grow beyond these limits, introduce a versioned manifest referencing
  bounded region files. Keep the old reader and migrate from a copy. Write and
  sync changed regions before replacing the manifest, retain the previous
  generation through verification and compact only proven redundant records.
  Regression cases must include negative coordinates, deliberate air, old
  dimensions, interrupted writes and cross-region entity movement.
