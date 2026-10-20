# Borrowed chunk output section projection handoff

Original source commit `855c39ae348548feda776cce8b0befa79c42f7d8` on `codex/chunk-output-projection-20261020`, direct parent `3566de9b9e49bff3587ac653c96f9c28c72366ba`. The adapter projects exactly one aligned16-block section from the bounded draft into4096 block and64 native quart-biome logical IDs. It retains immutable source/map borrows and debits caller credits only after all fallible staging succeeds.

The exact allocated product delta is [chunk_output_projection.rs](../../../crates/ironleaf-integration/src/chunk_output_projection.rs), [23 public tests](../../../crates/ironleaf-integration/tests/chunk_output_projection.rs), and one export in [integration lib.rs](../../../crates/ironleaf-integration/src/lib.rs). This note is the only fourth path. The draft owner, all numeric modules, existing block-map/editor projection machinery, Cargo dependencies and lock are unchanged. No host, packet, release or live-service file changed.

## Reference first and scope

Consulted the canonical [reference index](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_INDEX.md), [manifest](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_MANIFEST.json) and retained original output-boundary facts before implementation. This slice is original caller-mapped storage/index/work accounting on the assigned geometry, not a game algorithm; it has no new relevant decompiled-body dependency. No unrelated reference body, JDK source, runtime oracle, generated data or foreign implementation was read/imported. Existing26.3/protocol777/world5023 identities and provenance limitations remain unchanged.

The [draft owner](../../../crates/ironleaf-world/src/chunk_output.rs) and [prior handoff](CHUNK_OUTPUT_DRAFT-20261020.md) preserve Missing/Unknown/opaque-ID distinctions. Projection checks ONLY requested section cells. Missing or unknown cells elsewhere in the chunk do not block this logical section, and a successful section is not a complete generated chunk. Opaque mappings, including destination aliases, are not qualified semantic registries or direct wire membership.

## API and invariants

| Component | Behavior |
| --- | --- |
| `project_chunk_output_section` | Borrow draft, existing StateRegistryMap and new separately typed BiomeRegistryMap; accept aligned baseY in -64,-48,...,304; use exact block and native quart coordinates |
| `ChunkOutputSectionProjection` | Retain all three immutable borrows for output custody; expose read-only typed block/biome slices plus chunk/baseY/charged-work metadata; own no mutable source or send/publish token |
| Existing block map | Reuse `StateRegistryMap::get`, `ProjectedStateId`, explicit caller-declared local BlockState words, existing duplicate/negative/alias policy; no helper changes |
| `BiomeRegistryMap` | At most4096 entries; check configured cap, count, per-entry negative output ID then duplicate source; fallible owned copy; destination aliases allowed |
| `ProjectedBiomeId` | Separate nonnegative opaque domain with read-only value; never a ProjectedStateId or semantic proof |
| Work accounting | Reuse ProjectionLimits/ProjectionCredits; aggregate cells4160; conservative comparisons4096*block_map.len()+64*biome_map.len(); existing aggregate ceiling16777216 preserved |
| Refusal | Missing/Unknown retain exact draft domain/global dense index; unmapped blocks retain existing ProjectionError::UnmappedState; unmapped biomes have separate typed error |
| Atomic debit | All geometry/budget checks, both vector allocations and all source/mapping reads before one final credit assignment; no failure changes source/maps/credits |

Original layouts are x-fastest, then z, then blockY or quartY. The block source uses checked chunk*16 origins and the draft's existing coordinate admission. Quart origin uses checked chunk*4; quartY starts at baseY/4 and covers4 layers. No block-grid biome expansion, default air, fixed biome0, palette, light or heightmap substitution occurs.

Error order: invalid policy ceilings; insufficient combined cell policy; geometry; checked combined comparison sizing/policy; coordinate endpoint proofs; available work; both allocations; block scan; biome scan; sole debit. Within scans, source Missing/Unknown precedes that cell's mapping lookup. Both map sizes are charged conservatively even when lookups find earlier entries. A maximal4096-entry block map plus a nonempty biome map exceeds the existing aggregate comparison ceiling and refuses; this patch does not enlarge that ceiling.

The output's logical buffers are bounded4096/64 entries. Temporary allocations are fallible; no RSS promise or allocator-failure injection is claimed. The compile-fail E0502 example verifies a live projection prevents source mutation. Map ownership is also retained through immutable references; mappings expose no mutable entry slice.

## Checks and review

All checks used the established installed Rust1.99.0 toolchain, prepared Cargo cache, locked/offline Cargo, process-local auto-install disabled, one compiler job, one test thread and bounded1200-second stage timeouts. Fresh owned target storage demonstrates current source compilation in debug and release. No dependency fetch, tool installation, persistent environment/settings change or source-mtime refresh occurred.

| Check | Terminal result |
| --- | --- |
| Focused debug | 23 passed,0 failed |
| Focused optimized release | 23 passed,0 failed |
| Borrow compile-fail doctest | 1 passed,0 failed |
| Integration lib/integration regressions | 443 passed,0 failed,0 ignored across68 groups; includes23 focused cases, not additional unique coverage |
| Integration all-target check | PASS |
| Integration all-target Clippy | PASS with `-D warnings`, existing safety lints preserved |
| Scoped formatting | PASS, exactly three changed product paths, skip_children=true |

The public cases cover negative literal block strides1/16/256/4095 and quart strides1/4/16/63; baseY boundaries/alignment; selected-section-only completeness; combined cells/comparisons; exhausted credits; missing/unknown/unmapped cells in each domain including late biome failures; source preservation and retry; map cap/count/negative/duplicate admission; logical destination aliases; empty maps; maximal block-map aggregate refusal; exact4096-entry biome cap and charge; repeated projection custody; and i32::MAX output IDs. These are original logical fixtures, not native generator or registry evidence.

Self-review found no known blocking issue. Independent integration review remains pending. No normal-generation, native stage, semantic-registry, packet encoding, host renderer, persistence, publication, deployment or live access authority is supplied. G1 linkage, compound numeric literals, normal terrain and genuine comparisons remain open; genuine fixtures/paired comparisons remain0. The priority live-server issue and gameplay release remain entirely separate.

## Immutable check receipt and release

The complete source/check receipt below is retained as `/workspace/chunk-projection-validation-855c39ae/qualification-final.json`: **19060 bytes**, SHA-256 `d3981d32e7f9f3a3b850a70937a176b6373021f0ec61cbdb95c4ab2fc8e11557`. Exact raw logs stay at the owned paths recorded below; this note carries their hashes and complete small metadata packet, not an upload claim for the logs. No binaries are committed.

All seven owned check processes exited0, were reaped and checked absent. **Slot one released; zero owned jobs.** Survival retains its separate allocation; further checks require fresh integration activation.

```json
{
  "schema": "ironleaf-borrowed-chunk-section-projection-qualification-v1",
  "source_commit": "855c39ae348548feda776cce8b0befa79c42f7d8",
  "dependency_base": "3566de9b9e49bff3587ac653c96f9c28c72366ba",
  "branch": "codex/chunk-output-projection-20261020",
  "source_pins": [
    {
      "path": "crates/ironleaf-integration/src/chunk_output_projection.rs",
      "bytes": 9846,
      "sha256": "3de5323f02e92f6ad865c3928d6b301b9b6c2737a973afcf1e3c55ed9b5b6450",
      "mtime_ns": 1792469097652451442,
      "git_blob": "b2e672fdb0f3865215fe0f25c2ba8a2dbdb5b8b2"
    },
    {
      "path": "crates/ironleaf-integration/tests/chunk_output_projection.rs",
      "bytes": 18620,
      "sha256": "7014d1641d12a701a0e79320304bb80b3ecb80ab60d4e49d36a3d17856abb5ac",
      "mtime_ns": 1792469097665388697,
      "git_blob": "611a1555e52d02fcb45f61f3408bf96d142e7384"
    },
    {
      "path": "crates/ironleaf-integration/src/lib.rs",
      "bytes": 10193,
      "sha256": "18fb1b5003be406394a8cd1693428ebe5ee1e40b1c8720a54bbcf9b1f002994b",
      "mtime_ns": 1792468959292065203,
      "git_blob": "4c91fe6f5bc174ae5f49da21ced8a99cea2b6bb9"
    },
    {
      "path": "crates/ironleaf-integration/src/section_projection.rs",
      "bytes": 6463,
      "sha256": "f301598b1d2d3ebde3567b5867efeef503fe23c360499068acc9050b90c207cb",
      "mtime_ns": 1792468868125210261,
      "git_blob": "e31b70f98e07c80e045dec89866ec071c4938e90"
    },
    {
      "path": "crates/ironleaf-integration/src/editor_section_projection.rs",
      "bytes": 4092,
      "sha256": "ef1e10d268cd66afbdb908e4181f758691113757c3f46d8cc002e56e86ff7231",
      "mtime_ns": 1792468868125210261,
      "git_blob": "cde25cdc400cc7e4a525c20f5265d228c790c86a"
    },
    {
      "path": "crates/ironleaf-world/src/chunk_output.rs",
      "bytes": 10411,
      "sha256": "910eaad08e58c6f36216db4bd10bd589b0cf5a126149a45feadcdb865c4ac8d7",
      "mtime_ns": 1792468868147511167,
      "git_blob": "c4ed09f54a5d0bd3e3d30a57675f3e1f1d2ab116"
    },
    {
      "path": "crates/ironleaf-world/tests/chunk_output.rs",
      "bytes": 15959,
      "sha256": "63fe9f48700493ed07455b32a6186d4d0aea69b4166993b35f3381154411c10d",
      "mtime_ns": 1792468868148274078,
      "git_blob": "52545a5c1df6727c60c2463fe0e6e456ae3ed954"
    },
    {
      "path": "Cargo.lock",
      "bytes": 42248,
      "sha256": "0ca57ca7411d152f91746b5b10df0336a0c0329fc4e7041d027b36b4205cf532",
      "mtime_ns": 1792468868118423656,
      "git_blob": "8271f9536186e8ab174e763762edf080e6e5c76c"
    },
    {
      "path": "crates/ironleaf-world/src/unadjusted_normalization.rs",
      "bytes": 4924,
      "sha256": "b2093db64f45c6896139be784f0394f04dd0b98408951e27125248ec95e75798",
      "mtime_ns": 1792468868147511167,
      "git_blob": "6c6c8aabf640eeef7f61bc8d91d78674ced47ce5"
    },
    {
      "path": "crates/ironleaf-world/src/unadjusted_parameters.rs",
      "bytes": 1182,
      "sha256": "0b2a2e1967254d0dc5c4396f47f2d1e782aacf69e76856ca1bc0b90d692881b5",
      "mtime_ns": 1792468868147511167,
      "git_blob": "5af92b50b38082fff9734a6462ef6197f88e4eb0"
    },
    {
      "path": "crates/ironleaf-world/src/amplitude_plan.rs",
      "bytes": 4763,
      "sha256": "d8ca43e5fe30ca419e7660bf0c0093b6f8503646169142bdf20f7ad1b218110d",
      "mtime_ns": 1792468868147404869,
      "git_blob": "0f2f1c9c195dfc2a9116d0505503d96c36c3cb0f"
    },
    {
      "path": "crates/ironleaf-world/src/compensated_sum.rs",
      "bytes": 2291,
      "sha256": "9d169794a9e2f4046e1da1dbf4b4fdec9933c932b45731b6d6556b15e660834f",
      "mtime_ns": 1792468868147511167,
      "git_blob": "21b7cbb155c061ff99beabec7f22c9ae8ce7f106"
    },
    {
      "path": "crates/ironleaf-world/src/normal_deviation.rs",
      "bytes": 2641,
      "sha256": "90d5be68fff15ab80e38bc87ea36a7c4f9061469668c66a2a9eca120cf8cf6e9",
      "mtime_ns": 1792468868147511167,
      "git_blob": "a564e13890fe86a27f4d0c8d1e677c7032fcc3e2"
    },
    {
      "path": "crates/ironleaf-world/src/normal_factor.rs",
      "bytes": 1865,
      "sha256": "fc6b4efc48d6fbe4f84b8cc8af820cc8e7e5c06e0d05ca46fa2dac13d6ad3abb",
      "mtime_ns": 1792468868147511167,
      "git_blob": "a3624e998aea6e1da2c44aee5b4345ddb736637e"
    }
  ],
  "review": {
    "self_review": "one aligned section only; typed block/biome mappings; conservative combined work; both allocations and all mapping before sole debit; source/maps immutably borrowed",
    "independent_review": "PENDING integration review",
    "reference_first": "retained canonical index/manifest and original output boundary consulted; adapter is original caller-mapped logical layout with assigned geometry, no new game-specific or decompiled-body dependency; no duplicate reference study"
  },
  "checks": {
    "focused-debug": {
      "passed": 23,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "focused-release": {
      "passed": 23,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "borrow-doctest": {
      "passed": 1,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "integration-regressions": {
      "passed": 443,
      "failed": 0,
      "ignored": 0,
      "groups": 68
    },
    "all_target_check": "PASS",
    "strict_integration_all_target_clippy": "PASS -D warnings",
    "scoped_format": "PASS skip_children=true"
  },
  "processes": [
    {
      "stage": "focused-debug",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "test",
        "-p",
        "ironleaf-integration",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-projection-validation-855c39ae/target",
        "-v",
        "--test",
        "chunk_output_projection",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-projection",
      "pid": 4698,
      "started_utc": "2026-10-20T04:05:30.271616+00:00",
      "elapsed_seconds": 6.185780763626099,
      "exit_code": 0,
      "timed_out": false,
      "stopped": true,
      "pid_absent": true,
      "per_process_tool_selection": {
        "CARGO_HOME": "/workspace/tooling/cargo",
        "RUSTUP_HOME": "/workspace/tooling/rustup",
        "RUSTUP_TOOLCHAIN": "stable-x86_64-unknown-linux-gnu",
        "RUSTUP_AUTO_INSTALL": "0",
        "RUSTC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustc",
        "RUSTDOC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustdoc"
      },
      "logs": [
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/focused-debug.stdout.log",
          "bytes": 1638,
          "sha256": "3ec73163928a216c017b6f625e3b73c29af0a60096f91146c355f3f2a757cfef"
        },
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/focused-debug.stderr.log",
          "bytes": 11427,
          "sha256": "562df992d23dd18c5a7c328871c2e89c15e234a40b4c748c3351424402a9875e"
        }
      ]
    },
    {
      "stage": "focused-release",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "test",
        "-p",
        "ironleaf-integration",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-projection-validation-855c39ae/target",
        "-v",
        "--release",
        "--test",
        "chunk_output_projection",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-projection",
      "pid": 5355,
      "started_utc": "2026-10-20T04:05:36.458240+00:00",
      "elapsed_seconds": 9.472332000732422,
      "exit_code": 0,
      "timed_out": false,
      "stopped": true,
      "pid_absent": true,
      "per_process_tool_selection": {
        "CARGO_HOME": "/workspace/tooling/cargo",
        "RUSTUP_HOME": "/workspace/tooling/rustup",
        "RUSTUP_TOOLCHAIN": "stable-x86_64-unknown-linux-gnu",
        "RUSTUP_AUTO_INSTALL": "0",
        "RUSTC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustc",
        "RUSTDOC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustdoc"
      },
      "logs": [
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/focused-release.stdout.log",
          "bytes": 1638,
          "sha256": "afcd06d62dfe914267016c408d928396eb2ed5b491ad2def20afd1dc4e24eef0"
        },
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/focused-release.stderr.log",
          "bytes": 10877,
          "sha256": "1798c6e71236a25015c4ad766527f4d11f45c64a53d681af93a63810253bcf7c"
        }
      ]
    },
    {
      "stage": "borrow-doctest",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "test",
        "-p",
        "ironleaf-integration",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-projection-validation-855c39ae/target",
        "-v",
        "--doc",
        "chunk_output_projection",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-projection",
      "pid": 5527,
      "started_utc": "2026-10-20T04:05:45.931029+00:00",
      "elapsed_seconds": 0.2645261287689209,
      "exit_code": 0,
      "timed_out": false,
      "stopped": true,
      "pid_absent": true,
      "per_process_tool_selection": {
        "CARGO_HOME": "/workspace/tooling/cargo",
        "RUSTUP_HOME": "/workspace/tooling/rustup",
        "RUSTUP_TOOLCHAIN": "stable-x86_64-unknown-linux-gnu",
        "RUSTUP_AUTO_INSTALL": "0",
        "RUSTC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustc",
        "RUSTDOC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustdoc"
      },
      "logs": [
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/borrow-doctest.stdout.log",
          "bytes": 233,
          "sha256": "1e5a8787183198188d4e5d8c9a446942dad945ab13ad6ea7d47b3d7a59e329fc"
        },
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/borrow-doctest.stderr.log",
          "bytes": 2648,
          "sha256": "706dac0ab5be94ce24a49d65ca7da27cb2c13f77af4eb5adb101f26e8defc13f"
        }
      ]
    },
    {
      "stage": "integration-regressions",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "test",
        "-p",
        "ironleaf-integration",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-projection-validation-855c39ae/target",
        "-v",
        "--lib",
        "--tests",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-projection",
      "pid": 5536,
      "started_utc": "2026-10-20T04:05:46.195956+00:00",
      "elapsed_seconds": 25.369421243667603,
      "exit_code": 0,
      "timed_out": false,
      "stopped": true,
      "pid_absent": true,
      "per_process_tool_selection": {
        "CARGO_HOME": "/workspace/tooling/cargo",
        "RUSTUP_HOME": "/workspace/tooling/rustup",
        "RUSTUP_TOOLCHAIN": "stable-x86_64-unknown-linux-gnu",
        "RUSTUP_AUTO_INSTALL": "0",
        "RUSTC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustc",
        "RUSTDOC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustdoc"
      },
      "logs": [
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/integration-regressions.stdout.log",
          "bytes": 44648,
          "sha256": "8f6c442d4e544b6de3a0b1ea5012d8de89934be34f25e5c61b42147e4a5cb36c"
        },
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/integration-regressions.stderr.log",
          "bytes": 136909,
          "sha256": "0a2095c1403e596dcd1a92a158e01633f86c52c48b950139a1288c28624ac19b"
        }
      ]
    },
    {
      "stage": "all-target-check",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "check",
        "-p",
        "ironleaf-integration",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-projection-validation-855c39ae/target",
        "-v",
        "--all-targets"
      ],
      "cwd": "/workspace/Ironleaf-chunk-projection",
      "pid": 11270,
      "started_utc": "2026-10-20T04:06:11.565992+00:00",
      "elapsed_seconds": 8.660664081573486,
      "exit_code": 0,
      "timed_out": false,
      "stopped": true,
      "pid_absent": true,
      "per_process_tool_selection": {
        "CARGO_HOME": "/workspace/tooling/cargo",
        "RUSTUP_HOME": "/workspace/tooling/rustup",
        "RUSTUP_TOOLCHAIN": "stable-x86_64-unknown-linux-gnu",
        "RUSTUP_AUTO_INSTALL": "0",
        "RUSTC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustc",
        "RUSTDOC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustdoc"
      },
      "logs": [
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/all-target-check.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/all-target-check.stderr.log",
          "bytes": 139126,
          "sha256": "c528120efb4b955bf085778ba8a4d4006585c70119ba31d9620389bacedfcb95"
        }
      ]
    },
    {
      "stage": "strict-clippy",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "clippy",
        "-p",
        "ironleaf-integration",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-projection-validation-855c39ae/target",
        "-v",
        "--all-targets",
        "--",
        "-D",
        "warnings"
      ],
      "cwd": "/workspace/Ironleaf-chunk-projection",
      "pid": 11577,
      "started_utc": "2026-10-20T04:06:20.227482+00:00",
      "elapsed_seconds": 9.680353164672852,
      "exit_code": 0,
      "timed_out": false,
      "stopped": true,
      "pid_absent": true,
      "per_process_tool_selection": {
        "CARGO_HOME": "/workspace/tooling/cargo",
        "RUSTUP_HOME": "/workspace/tooling/rustup",
        "RUSTUP_TOOLCHAIN": "stable-x86_64-unknown-linux-gnu",
        "RUSTUP_AUTO_INSTALL": "0",
        "RUSTC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustc",
        "RUSTDOC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustdoc"
      },
      "logs": [
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/strict-clippy.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/strict-clippy.stderr.log",
          "bytes": 145738,
          "sha256": "b9f566c7b926da17342283f9af65dd8e200a2451932df0b4e701114ea883e5a6"
        }
      ]
    },
    {
      "stage": "format",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustfmt",
        "--edition",
        "2024",
        "--check",
        "--config",
        "skip_children=true",
        "crates/ironleaf-integration/src/chunk_output_projection.rs",
        "crates/ironleaf-integration/tests/chunk_output_projection.rs",
        "crates/ironleaf-integration/src/lib.rs"
      ],
      "cwd": "/workspace/Ironleaf-chunk-projection",
      "pid": 11817,
      "started_utc": "2026-10-20T04:06:29.908378+00:00",
      "elapsed_seconds": 0.03218364715576172,
      "exit_code": 0,
      "timed_out": false,
      "stopped": true,
      "pid_absent": true,
      "per_process_tool_selection": {
        "CARGO_HOME": "/workspace/tooling/cargo",
        "RUSTUP_HOME": "/workspace/tooling/rustup",
        "RUSTUP_TOOLCHAIN": "stable-x86_64-unknown-linux-gnu",
        "RUSTUP_AUTO_INSTALL": "0",
        "RUSTC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustc",
        "RUSTDOC": "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/rustdoc"
      },
      "logs": [
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/format.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-projection-validation-855c39ae/format.stderr.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        }
      ]
    }
  ],
  "compiled_artifacts": [
    {
      "path": "/workspace/chunk-projection-validation-855c39ae/target/debug/deps/chunk_output_projection-7d047c275a614716",
      "bytes": 16827696,
      "sha256": "d084edcc54919b29eb76b43a492146cb4c37340e9bd70dcf7d946fff60ebdcbc"
    },
    {
      "path": "/workspace/chunk-projection-validation-855c39ae/target/debug/deps/libironleaf_integration-287f89f7177c4fd6.rlib",
      "bytes": 20763844,
      "sha256": "5c88d51dea10e725f76f8c84f7a96c9c4f3034211deffb5ee12e782410d2de4e"
    },
    {
      "path": "/workspace/chunk-projection-validation-855c39ae/target/release/deps/chunk_output_projection-0bafd2319d2b837e",
      "bytes": 1179128,
      "sha256": "65b958606d6ab69bb868e27f2dbd7afc77d02997c807f4682a5c45cf2497f8b2"
    },
    {
      "path": "/workspace/chunk-projection-validation-855c39ae/target/release/deps/libironleaf_integration-7ea2380d1200a395.rlib",
      "bytes": 3858270,
      "sha256": "fa31fb062091cd7177e173bec72b9764d68692c15d13320aa96e7643e04c56c9"
    }
  ],
  "source_hashes_and_mtimes_unchanged": true,
  "draft_and_numeric_owner_unchanged": true,
  "existing_block_map_and_editor_projection_unchanged": true,
  "cargo_lock_unchanged": true,
  "dependency_fetch_or_tool_install": false,
  "all_owned_jobs_stopped": true,
  "compiler_slot_one": "RELEASED; zero owned jobs",
  "scope_limits": [
    "block/biome IDs and mapping destinations remain opaque, destination aliases are allowed as logical declarations only",
    "4096 block cells plus64 native quart cells; only requested aligned section completeness checked",
    "no packet encoding, host renderer, qualified semantic registry, native stage, persistence, publication, deployment or live service action",
    "existing aggregate comparison ceiling 16777216 retained, no resource expansion",
    "allocator failure injection and RSS measurement not performed; all fallible staging precedes credit debit",
    "G1 linkage, compound numeric gaps, normal generation remain open; genuine fixtures/comparisons0"
  ]
}
```
