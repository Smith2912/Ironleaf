# C3d Linux validation and continuation receipt

This receipt is original source/test evidence, not independent review, integration,
native menu activation, real-client acceptance or deployment qualification.

## Source and allocation

Received base `185017f2aee0631ccd50e69a31bbfae52c175052`, original WIP source
`9809a364cbe2cc402a190ceac8a07fe20fd8d149`, inherited component parent
`08b4b4b97c5f210743093e8409f292c45b76e8c2`. Formatting-only source checkpoint:
`0774f6ef6c5b545a2b9880dabe7e59869229ec07`. The two current Rust files are exactly
the output of installed rustfmt edition2024 applied to the received base bytes;
`06-format-equivalence.json` records both equality results. No semantic edits,
assertion/count/output/replay weakening or new ownership/kernel was needed.

ROOT allocated one compiler job, <=1200 seconds per check, offline/locked,
these two Rust paths and this one note only. Qualification's repair checkpoint
`92cc8f0572078bfd75720ba22e050da2e5a38648` was neither merged nor edited.

- `crates/ironleaf-host/src/slice.rs`: 21730 bytes; SHA256 `531e223decb708f501c7bb5572b2c2bd7c61c7ec61856100578ddbbe73188de0`; Git blob `98af93e4c0e2854e0405931921d52a236ad26414`.
- `crates/ironleaf-host/tests/controlled_actions.rs`: 33199 bytes; SHA256 `24dfb27a26a713f3dd730008968943f4e7060bf4ee7396ebfa5eb191aaec5541`; Git blob `e05f02ab9f873d9d8e1c34cb1f936f09126dda37`.

## Checks and actual process receipts

Commands used the explicit existing directory
`/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin`,
Rust/Cargo1.99.0, `CARGO_HOME=/workspace/tooling/cargo`, owned target
`/workspace/c3d-validation-20261020/target`, owned temporary directory
`/workspace/c3d-validation-20261020/tmp`. Cargo checks used `--locked --offline -j1`.
All launched checks reached terminal exit0; no failed check receipt was discarded.

| Check | PID | Exit | Seconds | Result |
|---|---:|---:|---:|---|
| rustfmt two files | 889 | 0 | 0.064 | formatted |
| cargo test -p ironleaf-host --test controlled_actions --no-run | 891 | 0 | 10.971 | compiled |
| cargo test -p ironleaf-host --test controlled_actions -- --test-threads=1 | 1988 | 0 | 0.064 | 4 passed |
| cargo test -p ironleaf-host -- --test-threads=1 | 1997 | 0 | 60.329 | 299 passed, 0 failed, 1 ignored |
| cargo clippy -p ironleaf-host --all-targets -- -D warnings | 4569 | 0 | 17.476 | boundary incident below |
| rustfmt --edition2024 --check two files | 4616 | 0 | — | passed |
| git diff --check | 4617 | 0 | — | passed |
| strict host clippy, original toolchain, auto-install disabled | 4775 | 0 | 9.197 | passed |

The ignored pre-existing test is
`diagnostic_connection::railway60_tests::railway_real_sixty_seconds_supported_actions_and_graceful_deadline`;
it requires separate bounded wall-clock qualification. The host suite includes the
four controlled tests; those are not 303 distinct passing tests. No workspace-wide,
qualifier integration, native controller, Java/server or real-client checks ran.

## Toolchain installation boundary incident

The first strict-clippy command used explicit existing Cargo and RUSTC paths but
left `RUSTUP_TOOLCHAIN` and `RUSTUP_AUTO_INSTALL` unset. Its dispatch invoked
rustup resolution of the repository's `rust-toolchain.toml` pin `1.99.0`.
The exact log states the missing named toolchain was auto-installed, downloading
five components. This crossed ROOT's no-install boundary; successful exit does
not make that instruction satisfied. The entire log and process receipt remain.

The previously present directory was `stable-x86_64-unknown-linux-gnu`. Added
state is `/workspace/tooling/rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu`,
its named update-hash file (contents `ce6dddc886364f8d7865`), and download/tmp
activity. `10-toolchain-custody.json` records directory file counts/bytes and exact
paths/sizes/SHA256 for compiler, Cargo, cargo-clippy, clippy-driver and rustfmt in
both directories. All five selected binary hashes match. Persistent settings
still select stable, have no overrides, and retain their earlier modification time.
No toolchain was deleted or rolled back, no persistent setting was changed, and
no subsequent installation was attempted. Parent/ROOT retain reconciliation.

The one corrective strict-clippy run used per-command
`RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu`, `RUSTUP_AUTO_INSTALL=0`,
explicit CARGO/RUSTC/RUSTDOC and existing toolchain bin first in PATH. It exited0
without sync/download/install output. Passed test suites were not repeated.

## Source-only review and smallest next scope

Read the existing index/manifest at guidance
`a64776d7e8f4728d1198a2a8e3000746be4b1ebe` and retained finite facts before work.
Existing private reference commit is `70d6596173e53d4191e0b815ccc6f1af45bda098`,
Minecraft26.3/protocol777/world5023/Java25. Receipt already verified authenticated
pinned-file access. No new reference body, dataset or runtime was imported.

No concrete functional defect was found in the seven same-owner forwards in
`slice.rs:122..189`. They return the existing owner's prepare guards and retain
its sequence/custody authority. Passing semantic tests do not activate them in a
native connection: source search found no production callers outside this wrapper.

1. **Native table projection is absent.** `survival_projection.rs:175..210` only
   projects player custody; result/equipment/grid cells remain empty and table
   inputs are absent. `gameplay_inventory.rs:289..298` always emits container0.
   Thus reusing it as a table update would route slot45 as player offhand rather
   than the table's last hotbar position, omit the derived result/grid, and target
   the wrong container. This is a concrete unsafe reuse scenario, not a regression
   introduced by the forwards. Next scope should add a distinct pure table/player
   projection and literal role/slot/cursor tests, retaining the existing custody.
   Numeric menu/packet bindings and primitive codecs remain unproved by the finite
   packet and must be established from permitted existing evidence first.
2. **Controller transaction/output coupling is untested here.** The four tests call
   logical actions directly. The quota tests exercise real inventory encoding
   refusal but do not reserve the complete block/entity/motion plus menu output.
   `survival_transactions.rs:280..303` exposes these prepared outputs and commits
   them together. A future allocated adapter must encode/reserve every required
   output before one commit and discard on any refusal. Minimal regressions:
   each output failure, stale container/state/menu binding, repeated result take,
   and table45/offhand distinction. Never reconstruct the custody owner per click.
3. **Reopen is in-memory, not durable reconnect.** The first test hands typed parts
   directly to `restore_controlled_with_motion` with empty table/cursor. The
   `ControlledSessionParts` contract at `survival_transactions.rs:160..173` explicitly
   supplies no codec/disk receipt. Native/real-session reconnect with nonempty
   grid/cursor, full inventory and a failed save is still unproved. C5 store/session
   owner must supply that integration; do not replace it. Minimal later tests:
   nonempty table/cursor checkpoint, write refusal retention, exact restart custody,
   and invalidation of old menu/sequence authority.
4. Existing tests cover negative chunk coordinates but only face1 placement and
   successful crafting capacity. Smallest follow-on inside the current two paths:
   six-face/edge placement guard discard+retry, full inventory result/close refusal
   retaining inputs/cursor, and nonempty typed handback/reopen. Keep literal material,
   wear, output, replay and single-owner assertions. These additions require the
   next explicit allocation; they were not implemented in this receipt.

Request the next nonoverlapping regression allocation through coordinator
`01a1539a-e4ec-71c6-96f7-d2ee311af021`. Native projection/controller and C5 integration
require explicit owner/path expansion. No callable cross-thread send tool was exposed
in this environment, so this note and final response carry that request to parent/ROOT.
Independent review of `08b4b4b9..0774f6ef` two-path source remains required.
C3d is not declared complete. Release/live-save custody stays with ROOT.

## Retained receipt manifest

Original full logs/JSON remain in `/workspace/c3d-validation-20261020/` outside
product source, build input and deployment. The hashes below bind exact receipts;
no cache/target/reference bodies, credentials or live saves are committed.

| Receipt | Bytes | SHA256 |
|---|---:|---|
| `01-format.json` | 378 | `9d54801ecd5a25bf1112d705a457ee10803d1d1f4c029347a2168916b933f2a5` |
| `01-format.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `02-controlled-compile.json` | 406 | `755e1a78a23c54bfc655b104df660ea8e6c0903172fd406f777023d073ea0f63` |
| `02-controlled-compile.log` | 1106 | `786c41c3a1739ca36912e50487aedc300123e602cff1cb56fc8ec101f7cf1958` |
| `03-controlled-tests.json` | 422 | `92174b8176fc31288d6729dea7a6458a34d2e29d5f4b1e852fbeeee549a5960d` |
| `03-controlled-tests.log` | 682 | `69a8e515572c8bfdc05c01fe72e6febf8ee2cbfeb3ff44c28955b5a729cb87d9` |
| `04-host-tests.json` | 377 | `a1f334ea425c7ae0d6adc7c232a09b5d399e65b22efb9340469d9983f552bc6b` |
| `04-host-tests.log` | 40963 | `1e33970c76b1078422b5fd08574e96c81d724d59ed3d0979dc2345055d49a970` |
| `05-host-clippy.json` | 403 | `c8a98366697d39fdde65c75226f0d7fad351455bbe76d1bd1c6cf2a140e1c02a` |
| `05-host-clippy.log` | 1409 | `a061e7a2dfd95db68dc1d98b820fd7b3488b215e8c5a16664608d77fe24fcf89` |
| `06-format-equivalence.json` | 272 | `bac67397ad3723ca6c8b65c6e017441c3585f92cce26e43ff739cddb3037dd48` |
| `07-fmt-check.json` | 30 | `dc0faede6fef01fd1fcc16c7593d2ffd8db73ee5d79c96d357ca9cedd07ce8c6` |
| `07-fmt-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `08-diff-check.json` | 30 | `4fbdcb6b9f304f153d0a224e6f5f934226baf54e0113a05cfce74c1a9186c9aa` |
| `08-diff-check.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `09-original-toolchain-clippy.json` | 501 | `0ab3ec03301566c2465c8c1e4da8bb9455c2bbdd65e338a3d19b3f86c9063794` |
| `09-original-toolchain-clippy.log` | 972 | `8c0d3f5ce276dc61b2dbaaa4e8d75c21b38c20d3888582219ca3a8fa9887b8c8` |
| `10-toolchain-custody.json` | 3100 | `f733f4f54faeea1b553cc8a549e814ac3737f85a194b9187cd947ee38b95dc2a` |
