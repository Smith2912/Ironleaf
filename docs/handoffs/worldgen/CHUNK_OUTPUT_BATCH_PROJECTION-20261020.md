# Full draft projection batch handoff

Original source commit `3c18f1b8fb6237c678b07454f0f095c86981c88e` on `codex/chunk-output-batch-20261020`, direct parent `13e38a7929184e024777186dce616dcb3191a0b0`. The new batch stages exactly24 ascending sections of one fixed output draft. Caller credits are updated only after every section succeeds and private working credits reach the expected zero remainder.

Exact product scope: [chunk_output_batch_projection.rs](../../../crates/ironleaf-integration/src/chunk_output_batch_projection.rs), [18 public tests](../../../crates/ironleaf-integration/tests/chunk_output_batch_projection.rs), and one module export in [integration lib.rs](../../../crates/ironleaf-integration/src/lib.rs). This note is the only fourth path. The reviewed [single-section adapter](../../../crates/ironleaf-integration/src/chunk_output_projection.rs), its tests, draft owner, numeric modules, existing block maps/credit machinery, dependencies and lock are unchanged. No live/release files changed.

## Reference first and reuse

Consulted retained canonical [reference index](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_INDEX.md) and [manifest](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_MANIFEST.json), the original fixed output boundary and [section handoff](CHUNK_OUTPUT_PROJECTION-20261020.md). The new code is original staging/work-accounting composition of admitted interfaces, with no new relevant game-algorithm/decompiled-body dependency. No unrelated foreign source, duplicate JDK/numeric study, runtime oracle or extracted data was read/imported. Existing reference identities, G1 and provenance limits remain unchanged.

## API and all or nothing behavior

| Component | Contract |
| --- | --- |
| `project_chunk_output_batch` | Borrow one draft and both maps; stage24 unchanged adapter calls at baseY -64,-48,...,304 in exact order |
| `BatchLimits` | Bound total99840 cells, conservative WHOLE-batch comparisons and logical heap element storage; invalid policy ceilings refuse |
| `BATCH_STORAGE_BYTES` | Outer24 section-record elements plus98304 ProjectedStateId and1536 ProjectedBiomeId elements; compile-time cardinality checks tie this accounting to section/domain sizes |
| `ChunkOutputProjectionBatch` | Read-only section slice, chunk and charged-work metadata; each section retains immutable draft/map borrows; no mutable section access or allocating Clone |
| Private working credits | Reserve exactly the computed whole-batch cells/comparisons locally; per-section successful debits never touch caller credits |
| `BatchError::Section` | Preserve the unchanged adapter error plus exact section index, including missing/unknown/unmapped cells and inner allocation failures |
| Completion | Require private credits fully consumed, construct logical result, then one caller credit assignment; no fallible staging remains after that assignment |

Aggregate comparisons are24*(4096*block_map.len()+64*biome_map.len()), with checked multiplication/addition. The existing16777216 comparison ceiling applies to the WHOLE batch, never24 times that ceiling. For a one-entry block and one-entry biome map, charge is99840 cells and99840 comparisons. A170-entry block map and one-entry biome map charge16713216 comparisons and fit;171 block entries exceed the aggregate ceiling even though a single section would fit. Destination aliases remain permissible logical declarations, not semantic identity proof.

Error order is invalid policy ceiling; total-cell limit; logical storage limit; checked aggregate comparison sizing/policy; available caller work; bounded outer allocation; section0 through23; final private-credit invariant. Both outer and all inner allocations are fallible and precede caller debit. The outer vector reserves24 records before pushing, and each unchanged section adapter stages its own4096/64 cells. A late error drops only this invocation's private staging. No prior caller batch is passed mutably or replaced.

`BATCH_STORAGE_BYTES` is a logical element bound, not RSS or allocator overhead. Borrowed draft/maps, caller input, and any prior retained batch are excluded. A larger allowed storage budget does not enlarge the24-section geometry. Allocation-budget refusal is tested; actual allocator-failure injection was not performed. Preservation under actual allocation refusal follows the source's fallible staging-before-debit ordering, not a claimed OOM experiment.

Successful return proves only requested opaque cells were mapped through caller declarations across24 logical sections. It grants no packet encoding, host renderer, qualified registry, normal generation, native stage, persistence, publication or delivery authority. No heightmap, light, metadata, dependency-neighbor or effective generator identity is created. G1 linkage, compound literal gaps and normal generation remain open; genuine fixture/comparison counts remain0.

## Validation

Sequential checks used installed Rust1.99.0, existing prepared cache, locked/offline Cargo, process-local auto-install disabled, one compiler job, one test thread and1200-second stage bounds. A fresh owned target records current-source debug/release compilation. Source hashes/mtimes and frozen lock remain unchanged; no fetch, tool installation or persistent settings mutation occurred.

| Check | Terminal result |
| --- | --- |
| Focused debug | 18 passed,0 failed |
| Focused optimized release | 18 passed,0 failed |
| Batch borrow E0502 compile-fail | 1 passed,0 failed; unchanged section doctest filtered, previously qualified |
| Integration lib/integration regressions | 461 passed,0 failed,0 ignored across69 groups; includes18 new cases, not an additional unique total |
| All-target integration check | PASS |
| Strict all-target integration Clippy | PASS with -D warnings and existing safety lints |
| Scoped format check | PASS, exactly three changed product paths, skip_children=true |

The18 cases cover complete ordered geometry and negative-coordinate per-section markers; exact/excess work; policy ceilings; aggregate cell/storage/comparison refusal before source staging; whole-batch comparison ceiling and a near-ceiling successful map; first and last missing block cells; last unknown biome; late unmapped blocks/biomes; previous successful output preservation; retry after late source repair; repeated success charges; and empty maps refusing rather than creating defaults. The compile-fail example proves the batch retains the source borrow. Raw cell semantics and registry/generation attribution are deliberately unqualified.

Self-review found no known blocking issue; independent integration review remains pending. No packet, host, persistence, live-service, release or save operation was performed.

## Immutable receipt and slot release

The complete original source/check receipt below is retained at `/workspace/chunk-batch-validation-3c18f1b8/qualification-final.json`: **19308 bytes**, SHA-256 `f393df30341f962cfc369e66ad9e21ac85911e3e985cae25dd20078acc32a025`. Raw logs remain at the owned paths in the receipt; the note carries exact hashes and the full small metadata packet without claiming raw-log upload. No binaries are committed.

All seven owned check processes exited0, were reaped and checked absent. **Slot one released; zero owned jobs.** Survival and release remain separate allocations; further checks require fresh integration activation.

```json
{
  "schema": "ironleaf-full-draft-projection-batch-qualification-v1",
  "source_commit": "3c18f1b8fb6237c678b07454f0f095c86981c88e",
  "dependency_base": "13e38a7929184e024777186dce616dcb3191a0b0",
  "branch": "codex/chunk-output-batch-20261020",
  "source_pins": [
    {
      "path": "crates/ironleaf-integration/src/chunk_output_batch_projection.rs",
      "bytes": 6245,
      "sha256": "b3c55428a9d4d5896dc95f9740ccea33b8bfea0d8a7e690d8e70a0cb785c503b",
      "mtime_ns": 1792469593280796971,
      "git_blob": "d10a1a28338d88d966b95776efb065005e7fba27"
    },
    {
      "path": "crates/ironleaf-integration/tests/chunk_output_batch_projection.rs",
      "bytes": 15869,
      "sha256": "193819d376dc5e60cd4f1e542e557e4a7ac6b67848294dc6bbad62984542de80",
      "mtime_ns": 1792469625372759000,
      "git_blob": "fdbdba5fdb68df5fc8f620506035646e6793cc53"
    },
    {
      "path": "crates/ironleaf-integration/src/lib.rs",
      "bytes": 10232,
      "sha256": "2f1d508e5a75df75c67e3aa373c5acb750d1d78003918a77cd834e196a898548",
      "mtime_ns": 1792469495810207330,
      "git_blob": "290a34d5eb549ebeb8fe93d8af885089f280b1dd"
    },
    {
      "path": "crates/ironleaf-integration/src/chunk_output_projection.rs",
      "bytes": 9846,
      "sha256": "3de5323f02e92f6ad865c3928d6b301b9b6c2737a973afcf1e3c55ed9b5b6450",
      "mtime_ns": 1792469426023391551,
      "git_blob": "b2e672fdb0f3865215fe0f25c2ba8a2dbdb5b8b2"
    },
    {
      "path": "crates/ironleaf-integration/tests/chunk_output_projection.rs",
      "bytes": 18620,
      "sha256": "7014d1641d12a701a0e79320304bb80b3ecb80ab60d4e49d36a3d17856abb5ac",
      "mtime_ns": 1792469426026566769,
      "git_blob": "611a1555e52d02fcb45f61f3408bf96d142e7384"
    },
    {
      "path": "crates/ironleaf-integration/src/section_projection.rs",
      "bytes": 6463,
      "sha256": "f301598b1d2d3ebde3567b5867efeef503fe23c360499068acc9050b90c207cb",
      "mtime_ns": 1792469426023391551,
      "git_blob": "e31b70f98e07c80e045dec89866ec071c4938e90"
    },
    {
      "path": "crates/ironleaf-world/src/chunk_output.rs",
      "bytes": 10411,
      "sha256": "910eaad08e58c6f36216db4bd10bd589b0cf5a126149a45feadcdb865c4ac8d7",
      "mtime_ns": 1792469426047354755,
      "git_blob": "c4ed09f54a5d0bd3e3d30a57675f3e1f1d2ab116"
    },
    {
      "path": "crates/ironleaf-world/tests/chunk_output.rs",
      "bytes": 15959,
      "sha256": "63fe9f48700493ed07455b32a6186d4d0aea69b4166993b35f3381154411c10d",
      "mtime_ns": 1792469426048096545,
      "git_blob": "52545a5c1df6727c60c2463fe0e6e456ae3ed954"
    },
    {
      "path": "Cargo.lock",
      "bytes": 42248,
      "sha256": "0ca57ca7411d152f91746b5b10df0336a0c0329fc4e7041d027b36b4205cf532",
      "mtime_ns": 1792469426016154089,
      "git_blob": "8271f9536186e8ab174e763762edf080e6e5c76c"
    },
    {
      "path": "crates/ironleaf-world/src/unadjusted_normalization.rs",
      "bytes": 4924,
      "sha256": "b2093db64f45c6896139be784f0394f04dd0b98408951e27125248ec95e75798",
      "mtime_ns": 1792469426047354755,
      "git_blob": "6c6c8aabf640eeef7f61bc8d91d78674ced47ce5"
    },
    {
      "path": "crates/ironleaf-world/src/unadjusted_parameters.rs",
      "bytes": 1182,
      "sha256": "0b2a2e1967254d0dc5c4396f47f2d1e782aacf69e76856ca1bc0b90d692881b5",
      "mtime_ns": 1792469426047354755,
      "git_blob": "5af92b50b38082fff9734a6462ef6197f88e4eb0"
    },
    {
      "path": "crates/ironleaf-world/src/amplitude_plan.rs",
      "bytes": 4763,
      "sha256": "d8ca43e5fe30ca419e7660bf0c0093b6f8503646169142bdf20f7ad1b218110d",
      "mtime_ns": 1792469426047267045,
      "git_blob": "0f2f1c9c195dfc2a9116d0505503d96c36c3cb0f"
    },
    {
      "path": "crates/ironleaf-world/src/compensated_sum.rs",
      "bytes": 2291,
      "sha256": "9d169794a9e2f4046e1da1dbf4b4fdec9933c932b45731b6d6556b15e660834f",
      "mtime_ns": 1792469426047354755,
      "git_blob": "21b7cbb155c061ff99beabec7f22c9ae8ce7f106"
    },
    {
      "path": "crates/ironleaf-world/src/normal_deviation.rs",
      "bytes": 2641,
      "sha256": "90d5be68fff15ab80e38bc87ea36a7c4f9061469668c66a2a9eca120cf8cf6e9",
      "mtime_ns": 1792469426047354755,
      "git_blob": "a564e13890fe86a27f4d0c8d1e677c7032fcc3e2"
    },
    {
      "path": "crates/ironleaf-world/src/normal_factor.rs",
      "bytes": 1865,
      "sha256": "fc6b4efc48d6fbe4f84b8cc8af820cc8e7e5c06e0d05ca46fa2dac13d6ad3abb",
      "mtime_ns": 1792469426047354755,
      "git_blob": "a3624e998aea6e1da2c44aee5b4345ddb736637e"
    }
  ],
  "review": {
    "self_review": "fixed24 ordered sections; checked aggregate comparison sizing; explicit logical storage preflight; bounded outer allocation; unchanged single-section adapter uses private working credits; caller debit only after all sections and final private-credit invariant succeed",
    "independent_review": "PENDING integration review",
    "reference_first": "existing canonical reference index/manifest and original fixed-geometry boundaries consulted; this is original staging/accounting composition, no new relevant game-source dependency or foreign body study"
  },
  "checks": {
    "focused-debug": {
      "passed": 18,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "focused-release": {
      "passed": 18,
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
      "passed": 461,
      "failed": 0,
      "ignored": 0,
      "groups": 69
    },
    "all_target_check": "PASS",
    "strict_integration_all_targets_clippy": "PASS -D warnings",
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
        "/workspace/chunk-batch-validation-3c18f1b8/target",
        "-v",
        "--test",
        "chunk_output_batch_projection",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-batch",
      "pid": 12019,
      "started_utc": "2026-10-20T04:14:06.295052+00:00",
      "elapsed_seconds": 6.092517375946045,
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
          "path": "/workspace/chunk-batch-validation-3c18f1b8/focused-debug.stdout.log",
          "bytes": 1368,
          "sha256": "0f2c96cc51ea196d3aac7d0d70463d03057b6ed3a49c25ba82317170704107d6"
        },
        {
          "path": "/workspace/chunk-batch-validation-3c18f1b8/focused-debug.stderr.log",
          "bytes": 11155,
          "sha256": "b23de18150dca354e2863b24422e3f9fadddb1807373a1c8decacbf1176c7f97"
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
        "/workspace/chunk-batch-validation-3c18f1b8/target",
        "-v",
        "--release",
        "--test",
        "chunk_output_batch_projection",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-batch",
      "pid": 12674,
      "started_utc": "2026-10-20T04:14:12.388088+00:00",
      "elapsed_seconds": 9.710438251495361,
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
          "path": "/workspace/chunk-batch-validation-3c18f1b8/focused-release.stdout.log",
          "bytes": 1368,
          "sha256": "09f0fbd1cbf57423129f53eb37e1f0b2e92a3243d821ebd7f75454be6a9031f1"
        },
        {
          "path": "/workspace/chunk-batch-validation-3c18f1b8/focused-release.stderr.log",
          "bytes": 10650,
          "sha256": "444ca6c91de0df816b9e76a642a138ea0302f1d0c25a5de44b9ff4fd92584bca"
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
        "/workspace/chunk-batch-validation-3c18f1b8/target",
        "-v",
        "--doc",
        "chunk_output_batch_projection",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-batch",
      "pid": 12841,
      "started_utc": "2026-10-20T04:14:22.098901+00:00",
      "elapsed_seconds": 0.267667293548584,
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
          "path": "/workspace/chunk-batch-validation-3c18f1b8/borrow-doctest.stdout.log",
          "bytes": 245,
          "sha256": "8c71b9b872517b062c02b9ba73869bef89eb0a2e080e440b18a2de2c35ee97bd"
        },
        {
          "path": "/workspace/chunk-batch-validation-3c18f1b8/borrow-doctest.stderr.log",
          "bytes": 2564,
          "sha256": "fc2aeb4baf638ffa9ac1c4a012b47a0cd9af9bf76c8929b392a92a815b4ce911"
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
        "/workspace/chunk-batch-validation-3c18f1b8/target",
        "-v",
        "--lib",
        "--tests",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-batch",
      "pid": 12850,
      "started_utc": "2026-10-20T04:14:22.366987+00:00",
      "elapsed_seconds": 26.599578142166138,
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
          "path": "/workspace/chunk-batch-validation-3c18f1b8/integration-regressions.stdout.log",
          "bytes": 46016,
          "sha256": "2f34ac81010f7f5289df3a8d716764ba5d67de0ea175b9c1ba3f12d67226e730"
        },
        {
          "path": "/workspace/chunk-batch-validation-3c18f1b8/integration-regressions.stderr.log",
          "bytes": 134847,
          "sha256": "70b65810815c9d6f7d96bfbd3f0a28880cf673636fbfee9cd015173af7e4b750"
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
        "/workspace/chunk-batch-validation-3c18f1b8/target",
        "-v",
        "--all-targets"
      ],
      "cwd": "/workspace/Ironleaf-chunk-batch",
      "pid": 18659,
      "started_utc": "2026-10-20T04:14:48.967530+00:00",
      "elapsed_seconds": 9.521332740783691,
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
          "path": "/workspace/chunk-batch-validation-3c18f1b8/all-target-check.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-batch-validation-3c18f1b8/all-target-check.stderr.log",
          "bytes": 137043,
          "sha256": "93cab1a5b516ca16fb7d8a50f36e178cadd3899d5f3b192211eec27195f407cc"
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
        "/workspace/chunk-batch-validation-3c18f1b8/target",
        "-v",
        "--all-targets",
        "--",
        "-D",
        "warnings"
      ],
      "cwd": "/workspace/Ironleaf-chunk-batch",
      "pid": 18970,
      "started_utc": "2026-10-20T04:14:58.489440+00:00",
      "elapsed_seconds": 11.16292119026184,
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
          "path": "/workspace/chunk-batch-validation-3c18f1b8/strict-clippy.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-batch-validation-3c18f1b8/strict-clippy.stderr.log",
          "bytes": 143743,
          "sha256": "f9e2cc3bd413c206cca82cf7ad5734422fb5a88d5bcb73c453f03f62f779ffc4"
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
        "crates/ironleaf-integration/src/chunk_output_batch_projection.rs",
        "crates/ironleaf-integration/tests/chunk_output_batch_projection.rs",
        "crates/ironleaf-integration/src/lib.rs"
      ],
      "cwd": "/workspace/Ironleaf-chunk-batch",
      "pid": 19213,
      "started_utc": "2026-10-20T04:15:09.653004+00:00",
      "elapsed_seconds": 0.03206276893615723,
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
          "path": "/workspace/chunk-batch-validation-3c18f1b8/format.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-batch-validation-3c18f1b8/format.stderr.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        }
      ]
    }
  ],
  "compiled_artifacts": [
    {
      "path": "/workspace/chunk-batch-validation-3c18f1b8/target/debug/deps/chunk_output_batch_projection-8005dde06be03a38",
      "bytes": 16885080,
      "sha256": "f787d01ae880131d5ac640ba7a560fad6cc50cd655624c1de990d8d5a1966d9c"
    },
    {
      "path": "/workspace/chunk-batch-validation-3c18f1b8/target/debug/deps/libironleaf_integration-287f89f7177c4fd6.rlib",
      "bytes": 20920666,
      "sha256": "d4e2760e435593ed13ecbd9a096f133a1483877818b3c729d40e5ad8ad266698"
    },
    {
      "path": "/workspace/chunk-batch-validation-3c18f1b8/target/release/deps/chunk_output_batch_projection-06eedf41b06462e3",
      "bytes": 1171304,
      "sha256": "36f7d1099003b6fcc3d02bf0a65619a537780b2a7a58c5e2845be64bf14b986f"
    },
    {
      "path": "/workspace/chunk-batch-validation-3c18f1b8/target/release/deps/libironleaf_integration-7ea2380d1200a395.rlib",
      "bytes": 3885568,
      "sha256": "08dddb8e14f069b9cce6c7d3dd08e0293747cb916b3a6df88bd002e221cfec74"
    }
  ],
  "source_hashes_and_mtimes_unchanged": true,
  "single_section_adapter_unchanged": true,
  "draft_and_numeric_owner_unchanged": true,
  "existing_credit_and_block_map_machinery_unchanged": true,
  "cargo_lock_unchanged": true,
  "dependency_fetch_or_tool_install": false,
  "all_owned_jobs_stopped": true,
  "compiler_slot_one": "RELEASED; zero owned jobs",
  "scope_limits": [
    "24 logical section results only; returning a batch grants no packet/host/semantic-registry/generation-stage/persistence/publication authority",
    "aggregate comparison ceiling remains16777216 for the WHOLE batch, not per-section multiplied allowance",
    "allocation-budget refusal tested; actual allocator-failure injection and RSS measurement not performed; source keeps all fallible allocation before caller debit",
    "G1 linkage, compound numeric literal gaps, normal generation remain open; genuine fixtures and paired comparisons zero",
    "no live service, release, deployment or save changes"
  ]
}
```
