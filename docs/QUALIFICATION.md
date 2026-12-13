# Linux qualification and Java 26.3 acceptance

## Linux CI

[Alpha qualification](../.github/workflows/ironleaf-alpha-qualification.yml) runs on pushes to main and the alpha candidate once that branch contains the workflow. A maintainer can also run it through Actions. Select the workflow revision under **Use workflow from**, then choose **current** to test that revision or select one of the two source branches. Record the **source commit** printed in the job summary. For a cross-branch run, the Actions header identifies the workflow revision.

The Ubuntu x86-64 job verifies pinned toolchain binaries and the OpenSSL bootstrap, builds OpenSSL 3.5.9, fetches the workspace lock, and runs offline formatting, strict Clippy, workspace tests and example tests with a two-job Cargo limit. The `vanilla_diff` tests use synthetic data and local generation. Five native tests each run in a separate process because native initialization is process-wide. Each must report one passing test. The remaining Railway tests, release build, storage budget, expiry tests under UID 2626, deployment unit tests and configuration checks for both region preview and multiplayer must all pass. A skipped job or the compile-only test step of ordinary CI leaves this gate open.

### December 13 qualification runs

| Source | Workflow revision | Result |
| --- | --- | --- |
| Main `dd68ace7` | `17a52b70` | [Failed](https://github.com/Smith2912/Ironleaf/actions/runs/49081387692) on redstone deferral and villager gossip in `challenger_phase_cde`. |
| Alpha candidate `166249da` | `8624d9ee` | [Passed](https://github.com/Smith2912/Ironleaf/actions/runs/49082796502) with OpenSSL 3.5.9. The run passed 2,850 workspace tests and 376 Railway tests. One workspace test and three Railway tests were ignored. This revision checked region preview. |
| PR #14 `8e9fc160` | `8e9fc160` | [Passed](https://github.com/Smith2912/Ironleaf/actions/runs/49083315239) with OpenSSL 3.5.9. The run passed 2,995 workspace tests, eight example tests and 397 Railway tests. One workspace test and four Railway tests were ignored. Both worker configurations passed. |

Both green jobs passed strict workspace Clippy, the Railway release build, 14 expiry tests as UID 2626 and 25 deployment tests. Separate local runs passed the normally ignored 60-second deadline test and two native loopback cancellation tests. The remaining Railway exclusions are a subprocess entry point exercised by its parent and the signed-in login test. The optional Railway build still emits dead-code warnings.

The initial [alpha failure](https://github.com/Smith2912/Ironleaf/actions/runs/49081390011) came from a missing historical fixture. The source checkout now includes history so the structure test can read commit `2b0e90a6`. The bootstrap checkout remains pinned. Counts include all five isolated native tests once. The Linux runs do not establish client acceptance or deploy a worker.

## Read-only world comparison

Use a trusted, stopped, disposable vanilla world copy outside the repository. Record the server version, settings, seed, data packs, game time and region SHA-256 before comparing. Check the signed seed against `data/minecraft/world_gen_settings.dat` and the release against `level.dat`. The command takes the seed and dimension from the operator. A region file alone cannot establish either.

```sh
cargo build --release --locked --jobs 2 -p ironleaf-storage --example vanilla_diff
target/release/examples/vanilla_diff "$WORLD/dimensions/minecraft/overworld/region" 0 overworld 0 0
```

Supply a dimension's terrain directory, seed, dimension (`overworld`, `the_nether`, `the_end`) and **chunk** X and Z. Repeat for each sample. Preserve sibling external records. The reader uses the [Anvil limits](ANVIL.md) without opening an Anvil session or taking a lock. Concurrent writes invalidate the observation.

Each invocation builds a fresh 3×3 neighborhood in X then Z order and computes shape-aware lighting across its edges. The comparison covers every in-world block in the center, including air, and both light nibbles per cell. Missing block light is zero. For sky light the comparator treats an omitted layer in an occupied section as dark. Empty sections with no layer inherit the bottom row above. At the upper boundary, the default sky light is 15 in the Overworld and the End, and 0 in the Nether. These are decoding assumptions for omitted data. Padding provides boundary data only. Output shows up to eight differing world coordinates with tuples of numeric block state, sky light and block light, then totals for all cells. Exit 0 means the sample matched, 1 means differences, and 2 means the input or generation failed. A partial or unlit chunk cannot pass. This check does not compare entities, ticks, structures, biome IDs or heightmaps.

## Observed seed 0 differences

The [approved October 22 capture](https://github.com/Smith2912/Ironleaf/actions/runs/39792385351/job/119871399812) contains a partial world export. The December 13 comparison verified the archive digest and every raw file against its manifest. Rebuilding at `8e9fc160` and rerunning the nine comparisons produced identical output. The archive SHA-256 is `7e622816553a2306c9e39ebc874fe658c0e226752bfa713f1483ae1c0bef60e4`. The Overworld `r.0.0.mca` SHA-256 is `69e5fc21849e76d0d876582863f8df69b6d11720ebb5c45b1f749df06296934b`.

The saved level reports vanilla 26.3, data version 5023, the vanilla data pack and game time 4. The generation settings record seed 0, Overworld noise, structures enabled and no bonus chest. Only the origin was explicitly requested. The exported region contained nine full, lit chunks, each covering 98,304 cells from Y −64 through 319. All nine comparisons returned 1. A partial neighbor and a missing chunk each returned 2.

| Chunk X, Z | Block state differences | Sky light differences | Block light differences |
| --- | ---: | ---: | ---: |
| 0, 0 | 217 | 190 | 0 |
| 0, 1 | 1,049 | 1,196 | 0 |
| 0, 2 | 971 | 862 | 0 |
| 1, 0 | 90 | 149 | 1 |
| 1, 1 | 1,302 | 1,528 | 8 |
| 1, 2 | 860 | 1,013 | 0 |
| 2, 0 | 586 | 682 | 0 |
| 2, 1 | 739 | 605 | 40 |
| 2, 2 | 1,008 | 1,151 | 2 |
| **884,736 cells** | **6,822** | **7,376** | **51** |

A cell may differ in several columns. At (8, 64, 12) the saved state was 33697 and the generated state was air. At (2, 64, 12) both states were air but sky light was 14 in the save and 15 in Ironleaf. Terrain differences can also affect light. The snapshot cannot isolate generation order, intervening ticks or the cause of each mismatch. The [subsequent grouped replay](WORLDGEN_26_3_COMPARISON.md) used fresh saves for seeds `12345` and `-2026` in all three dimensions. Its results depend on generation order. No game files are included.

## External client and staging

Older builds reject v3 checkpoints containing more than 65,536 pending redstone ticks per dimension. The qualification branch allows 131,072 pending ticks and still executes at most 65,536 per step. The 8 MiB checkpoint limit still applies. Keep a pre-upgrade backup for rollback.

Use an unmodified, signed-in Java 26.3 client on an isolated test network. Record the server commit, client version, seed, UTC time, expected behavior, actual behavior and pass or failure for each step. Keep account identifiers, tokens, private endpoints, client files and saves out of evidence committed to Git.

Follow [online login verification](ONLINE_LOGIN_VERIFICATION.md) for the separate authentication check. It disconnects before Play. For gameplay use a fresh shell with the qualified release worker, its verified OpenSSL environment and the [multiplayer configuration](MULTIPLAYER_PLAY.md), including the chat authority when needed. Restrict network access before starting because the worker binds all interfaces on TCP 25565. Set `WORKER` to the release executable and `TEST_UUID` privately to the authorized player's hyphenated UUID.

```sh
unset IRONLEAF_SESSION_ROOT IRONLEAF_SESSION_EPOCH IRONLEAF_ALLOWED_UUIDS
export IRONLEAF_ALLOWED_UUID="${TEST_UUID:?}"
IRONLEAF_REGION_SAVE_DIR="$(mktemp -d)" || exit 1
export IRONLEAF_REGION_SAVE_DIR
export IRONLEAF_WORLD_MODE=overworld-multiplayer IRONLEAF_WORLD_SEED=0
export IRONLEAF_SESSION_POLICY=alpha30 IRONLEAF_YARD_PROFILE=material64
"${WORKER:?}" --check-config
```

Configuration validation does not open the save, load the chat authority or verify authentication. Keep the same directory and seed throughout the restart test. Never point the worker at a vanilla reference world.

1. After a successful configuration check, start `"$WORKER" --serve-overworld-multiplayer`. Confirm the listener starts and the signed-in client reaches Play.
2. Join, confirm terrain, move across chunk boundaries, gather materials, craft, place, mine, smelt, eat and verify inventory after reconnect.
3. Observe damage, recovery, death, drops and respawn. Check a naturally spawned mob's movement, targeting and drops from the client.
4. Toggle a lever, wire, repeater and lamp circuit. Verify delays, power removal and consistent state after chunk reload.
5. Travel through a Nether portal and back, then enter the End. Check dimension changes, positions, inventory and terrain reloads. Complete the dragon encounter and verify the boss bar, death, rewards, exit portal and return.
6. Disconnect, then create the shutdown marker with `touch "$IRONLEAF_REGION_SAVE_DIR/.ironleaf-shutdown"` from a shell with the same directory setting. Wait for successful exit and verify that `region.ilrg` exists. Restart the same worker without repeating `mktemp` and verify player, block and dragon state. Report missing or duplicated items and failed transitions. Record which observations survive a restart.

Keep failed or unavailable steps open. A protocol peer, login-only test or server-side state assertion cannot demonstrate the client experience. Obtain gameplay and persistence sign-off and explicit maintainer approval before refreshing Railway. Confirm the target environment, existing volume, backup and rollback revision. After an approved refresh verify the deployed SHA, readiness, join and reconnect. Stop on save or compatibility errors and preserve the previous checkpoint for review.
