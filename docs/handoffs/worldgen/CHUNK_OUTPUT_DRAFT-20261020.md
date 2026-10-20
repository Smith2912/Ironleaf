# Bounded chunk output draft handoff

The original draft owner now stores complete fixed block and native quart-biome domains with explicit Missing/Unknown/Id cells. It does not generate terrain or qualify the supplied opaque IDs. Coverage completeness supplies no normal-generation, identity, stage, neighbor, persistence, publication or network authority.

Branch `codex/chunk-output-draft-20261020`; immutable source commit `7b3f7e90b109f6db076885916d9fd29ae6745bca`, direct parent `61442015ab83d82e3a34df51364a4e9ebee38459`. The three product paths are [chunk_output.rs](../../../crates/ironleaf-world/src/chunk_output.rs), [public tests](../../../crates/ironleaf-world/tests/chunk_output.rs), and the single module export in [lib.rs](../../../crates/ironleaf-world/src/lib.rs). This handoff is the only other allocated path. All six numeric source modules and Cargo manifests/lock remain unchanged.

## Reference and provenance

Read the canonical [reference index](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_INDEX.md) and [manifest](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_MANIFEST.json) first. The [original output boundary](https://github.com/Smith2912/Ironleaf/blob/317d79f5706f038e74722f0a3ee0d9a19e2b125b/docs/handoffs/worldgen/NORMAL_WORLD_OUTPUT_BOUNDARY-20261020.md) supplies the assigned finite geometry. Existing coordinate helpers supply Euclidean chunk/local partitioning. This is original bounded storage, not a newly studied native algorithm: there is no relevant new game-source-body dependency to resolve, and no unrelated decompiled source, duplicate JDK study, parser, reference transfer or external specification lookup was performed. Existing reference version26.3/protocol777/world5023 and exposure remain unchanged. No reference bodies or generated game datasets enter this patch.

## API and admitted scope

| API or type | Contract |
| --- | --- |
| `ChunkOutputDraft::new(position, limits)` | Checked whole-chunk i32 block-coordinate extent before logical cell/storage budgets and two fallible fixed-length allocations; initializes every cell Missing |
| `BlockCell` and `BiomeCell` | Separate typed opaque u32 domains; Id(0), Id(u32::MAX), Unknown and Missing remain distinct; no qualified semantic or wire mapping |
| `block_index` and `biome_index` | Blocks[-64,320), local16x16,98304 cells; native quart Y[-16,80), local4x4,1536 cells; x-fastest, then z, then Y; negative coordinates use Euclidean division |
| `block_cell` / `biome_cell` | Read explicit draft states; no implicit default or biome0 substitution |
| `block_id` / `biome_id` | Missing/Unknown refuse with exact domain/index; opaque word admission is not registry membership |
| `set_block` / `set_biome` | Incremental explicit state assignment; validate coordinates before mutation; return previous cell; failed writes preserve both domains |
| Read-only slices and coverage | Fixed logical domain lengths and bounded scans report known/missing/unknown counts; no mutable slices or infallible allocating Clone |
| `require_complete` | Scan blocks then biomes, stored order; refuse first nonknown cell; no completed-generator type or publish token |
| `replace_complete` | Both exact lengths checked before values; all block cells before biome cells; both fallible owned copies before either domain replacement; refusal leaves prior draft intact |

Constructor error order is coordinate overflow, total-cell limit, storage limit, then allocation capacity. Query error order is vertical interval, chunk membership, then internal invariant. Bulk admission error order is block length, biome length, first incomplete block, first incomplete biome, staging allocations. Counts/indexes refer to the dense domains, not global palette or semantic IDs.

The logical element storage bound is `STORAGE_BYTES`, computed from the two typed Cell sizes and fixed cell counts. It excludes caller data, Vec/allocator overhead and RSS. A complete replacement temporarily retains both old and staged domains. Increasing caller budgets never increases geometry. Allocation failure injection and peak RSS measurement were not performed; both staging allocations precede replacement by source construction. No runtime resource limits were changed.

## Qualification and literal cases

All checks ran sequentially with the already installed Rust1.99.0 toolchain, existing prepared Cargo cache, locked/offline Cargo, auto-install disabled, one compiler job and one test thread. A fresh owned target directory records current-source compilation. Source bytes/mtimes and frozen lock were unchanged after checks. No additional fetch or installation was needed.

| Check | Terminal result |
| --- | --- |
| Focused debug | 24 passed,0 failed |
| Focused optimized release | 24 passed,0 failed |
| World lib/integration regressions | 246 passed,0 failed,0 ignored across22 groups; includes the24 new cases, not an additional unique coverage total |
| World all-target check | PASS |
| World all-target Clippy | PASS with `-D warnings`, existing security lints preserved |
| Scoped formatting | PASS on exactly three product paths, `skip_children=true` |

The24 public cases cover literal domain cardinality; initial Missing counts; negative block strides0/15/16/256/98303; quart strides0/3/4/16/1535; half-open Y extremes; neighbor non-aliasing; full signed-coordinate endpoints and overflow; exact cell/storage budgets; nonexpanding larger budgets; distinct Missing/Unknown/zero/max IDs; repeated state/coverage transitions; refusal atomicity; exact complete replacement; both-lengths-before-values; excess length rejection; deterministic first nonknown cell; missing biome domain; late biome failure preserving prior complete buffers; input ownership; incremental complete-domain coverage; and read-only completeness refusal. All expected geometry/index literals are from the original assigned envelope, not native generation outputs.

Self-review found no known blocking issue. Independent integration review of the exact new source/tests and minimal export remains pending. Tests do not establish native algorithms, registry semantics, allocator-failure behavior, stage/dependency correctness or universal generation parity. G1 concrete stream/binary linkage and compound numerical-literal gaps remain open. Genuine fixtures and paired generated comparisons remain0; mismatch count is unmeasured. No heightmap, lighting, metadata, neighbor, snapshot, gameplay, save or release adapter was added.

## Check receipt and slot release

The complete original source/check receipt below is also retained byte-for-byte outside the product at `/workspace/chunk-output-validation-7b3f7e90/qualification-final.json`.

Receipt: **14326 bytes**, SHA-256 `c4a729569c9e1195cd5a11715a633aa30f499c16fde7d9c246ed9d2918f7575b`. Raw stdout/stderr and runner remain at the exact owned paths in the receipt; their hashes preserve immutable local evidence. The note carries the complete small metadata packet; it does not claim the raw logs were uploaded. No binaries are committed.

All six owned check processes exited0, were reaped and had their PIDs checked absent. **Slot one is released; zero owned jobs.** Survival slot two and all release/save allocation remain with their existing owners. Further checks require a fresh integration allocation.

```json
{
  "schema": "ironleaf-chunk-output-draft-qualification-v1",
  "source_commit": "7b3f7e90b109f6db076885916d9fd29ae6745bca",
  "dependency_base": "61442015ab83d82e3a34df51364a4e9ebee38459",
  "branch": "codex/chunk-output-draft-20261020",
  "source_pins": [
    {
      "path": "crates/ironleaf-world/src/chunk_output.rs",
      "bytes": 10411,
      "sha256": "910eaad08e58c6f36216db4bd10bd589b0cf5a126149a45feadcdb865c4ac8d7",
      "mtime_ns": 1792468494637986202,
      "git_blob": "c4ed09f54a5d0bd3e3d30a57675f3e1f1d2ab116"
    },
    {
      "path": "crates/ironleaf-world/tests/chunk_output.rs",
      "bytes": 15959,
      "sha256": "63fe9f48700493ed07455b32a6186d4d0aea69b4166993b35f3381154411c10d",
      "mtime_ns": 1792468494641986232,
      "git_blob": "52545a5c1df6727c60c2463fe0e6e456ae3ed954"
    },
    {
      "path": "crates/ironleaf-world/src/lib.rs",
      "bytes": 8984,
      "sha256": "66238c1e4bece63c8ec9bc8093d43469415c4db4cae1af6d32b9ffd0eea53662",
      "mtime_ns": 1792468415595256657,
      "git_blob": "89c27f90f7def108b6691ab0e3afbc218b95bdd0"
    },
    {
      "path": "Cargo.lock",
      "bytes": 42248,
      "sha256": "0ca57ca7411d152f91746b5b10df0336a0c0329fc4e7041d027b36b4205cf532",
      "mtime_ns": 1792468284787552695,
      "git_blob": "8271f9536186e8ab174e763762edf080e6e5c76c"
    }
  ],
  "review": {
    "self_review": "bounds/index arithmetic; typed opaque domains; no mutable slice; both allocations before replacement; no infallible clone; no source/helper/dependency changes outside allocation",
    "independent_review": "PENDING integration review",
    "reference_first": "canonical index/manifest and retained original output-boundary/route inventory read first; fixed geometry is assigned original storage policy, no game algorithm or relevant new decompiled-body dependency; no unrelated body read or duplicate numeric/JDK study"
  },
  "checks": {
    "focused-debug": {
      "passed": 24,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "focused-release": {
      "passed": 24,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "world-regressions": {
      "passed": 246,
      "failed": 0,
      "ignored": 0,
      "groups": 22
    },
    "all_target_check": "PASS",
    "strict_world_all_target_clippy": "PASS -D warnings",
    "scoped_format": "PASS skip_children=true"
  },
  "processes": [
    {
      "stage": "focused-debug",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "test",
        "-p",
        "ironleaf-world",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-output-validation-7b3f7e90/target",
        "-v",
        "--test",
        "chunk_output",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-output",
      "pid": 2545,
      "started_utc": "2026-10-20T03:55:53.565713+00:00",
      "elapsed_seconds": 1.2180237770080566,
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
          "path": "/workspace/chunk-output-validation-7b3f7e90/focused-debug.stdout.log",
          "bytes": 1749,
          "sha256": "83b29d5c566cb8d5ab558c9104de013bfb15d597f819490ae3519248fd73dee5"
        },
        {
          "path": "/workspace/chunk-output-validation-7b3f7e90/focused-debug.stderr.log",
          "bytes": 3207,
          "sha256": "0550209eac9c99d0e82bff7acaf8d1120b4d55f09546a3be028218c4de619598"
        }
      ]
    },
    {
      "stage": "focused-release",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "test",
        "-p",
        "ironleaf-world",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-output-validation-7b3f7e90/target",
        "-v",
        "--release",
        "--test",
        "chunk_output",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-output",
      "pid": 2742,
      "started_utc": "2026-10-20T03:55:54.784410+00:00",
      "elapsed_seconds": 1.7205445766448975,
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
          "path": "/workspace/chunk-output-validation-7b3f7e90/focused-release.stdout.log",
          "bytes": 1749,
          "sha256": "2a3c757cd54650bca50eb4aab1f337accb0778baba7155dd3d0d0d0854efde65"
        },
        {
          "path": "/workspace/chunk-output-validation-7b3f7e90/focused-release.stderr.log",
          "bytes": 3021,
          "sha256": "ad1cd634bf5b27e0371d0e88ba6c14cc70685d475bfae955065d7be72b176ad6"
        }
      ]
    },
    {
      "stage": "world-regressions",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "test",
        "-p",
        "ironleaf-world",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-output-validation-7b3f7e90/target",
        "-v",
        "--lib",
        "--tests",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-chunk-output",
      "pid": 2813,
      "started_utc": "2026-10-20T03:55:56.505343+00:00",
      "elapsed_seconds": 4.894188165664673,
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
          "path": "/workspace/chunk-output-validation-7b3f7e90/world-regressions.stdout.log",
          "bytes": 19576,
          "sha256": "825e07a8a189ea13debf03054fb2d4b14eec4eee0b440ad4f69a98c10298cfac"
        },
        {
          "path": "/workspace/chunk-output-validation-7b3f7e90/world-regressions.stderr.log",
          "bytes": 25256,
          "sha256": "4bdd9b3d1c2ba0d8bb81005225e8591fe0876727ef0dcbd62c2c4c3af6ce5a54"
        }
      ]
    },
    {
      "stage": "all-target-check",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "check",
        "-p",
        "ironleaf-world",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-output-validation-7b3f7e90/target",
        "-v",
        "--all-targets"
      ],
      "cwd": "/workspace/Ironleaf-chunk-output",
      "pid": 4259,
      "started_utc": "2026-10-20T03:56:01.400082+00:00",
      "elapsed_seconds": 1.829730749130249,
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
          "path": "/workspace/chunk-output-validation-7b3f7e90/all-target-check.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-output-validation-7b3f7e90/all-target-check.stderr.log",
          "bytes": 26545,
          "sha256": "36c262650b1d45baa34c304ca83a77b46c8eeac1643a903f2ff29b0aad6a4abe"
        }
      ]
    },
    {
      "stage": "strict-clippy",
      "command": [
        "/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo",
        "clippy",
        "-p",
        "ironleaf-world",
        "--locked",
        "--offline",
        "-j1",
        "--target-dir",
        "/workspace/chunk-output-validation-7b3f7e90/target",
        "-v",
        "--all-targets",
        "--",
        "-D",
        "warnings"
      ],
      "cwd": "/workspace/Ironleaf-chunk-output",
      "pid": 4362,
      "started_utc": "2026-10-20T03:56:03.230308+00:00",
      "elapsed_seconds": 2.175513744354248,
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
          "path": "/workspace/chunk-output-validation-7b3f7e90/strict-clippy.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-output-validation-7b3f7e90/strict-clippy.stderr.log",
          "bytes": 28720,
          "sha256": "c56e848c590b468dd77ce42ed35e9ba9c94c956e39fd335c52fd2ae8fa982f21"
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
        "crates/ironleaf-world/src/chunk_output.rs",
        "crates/ironleaf-world/tests/chunk_output.rs",
        "crates/ironleaf-world/src/lib.rs"
      ],
      "cwd": "/workspace/Ironleaf-chunk-output",
      "pid": 4449,
      "started_utc": "2026-10-20T03:56:05.406236+00:00",
      "elapsed_seconds": 0.01592850685119629,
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
          "path": "/workspace/chunk-output-validation-7b3f7e90/format.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/chunk-output-validation-7b3f7e90/format.stderr.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        }
      ]
    }
  ],
  "compiled_artifacts": [
    {
      "path": "/workspace/chunk-output-validation-7b3f7e90/target/debug/deps/chunk_output-fe270114dc298704",
      "bytes": 9522992,
      "sha256": "3736dede84d23287d6f176f5ae3a1cdf0eedfcd8f5cfb2575a769a7f28208323"
    },
    {
      "path": "/workspace/chunk-output-validation-7b3f7e90/target/debug/deps/libironleaf_world-71f8e7c5591b4a6b.rlib",
      "bytes": 5268258,
      "sha256": "5d0f48084b98251ed446b9702cd69232da5c5e410dbb74c9f2d3d125b7ce0433"
    },
    {
      "path": "/workspace/chunk-output-validation-7b3f7e90/target/release/deps/chunk_output-a4b6cc6b8347f7cc",
      "bytes": 1145736,
      "sha256": "538a8fb3f3beb26d9afb0769e3b96a0347c8d4dfbe15480204f9d7e31f825a14"
    },
    {
      "path": "/workspace/chunk-output-validation-7b3f7e90/target/release/deps/libironleaf_world-a18de7c2e94d82ba.rlib",
      "bytes": 663260,
      "sha256": "0282f16b34e1260034996bd73703eec619efcbc274b2d69f5d9c6cdadfc96637"
    }
  ],
  "runner": {
    "path": "/workspace/chunk-output-validation-7b3f7e90/run_checks.py",
    "bytes": 2902,
    "sha256": "9cb9b9438c308c5f96dc18248617de3efb95d2aa87cbd693955040d9ca6518fb"
  },
  "source_hashes_and_mtimes_unchanged": true,
  "all_six_numeric_modules_unchanged": true,
  "cargo_lock_unchanged": true,
  "dependency_fetch_or_tool_install": false,
  "no_persistent_settings_changes": true,
  "all_owned_jobs_stopped": true,
  "compiler_slot_one": "RELEASED; zero owned jobs",
  "scope_limits": [
    "draft cells carry opaque u32 words only; no qualified registry mapping",
    "require_complete checks cell coverage only; no native generator/status/identity or publication token",
    "no heightmap, lighting, metadata, neighbor admission, snapshot conversion, persistence or host route",
    "allocator-failure injection and peak RSS measurement not performed; logical storage bound excludes caller and allocator overhead; full replacement holds old and staged domains",
    "no vanilla/JVM/reference capture, server, deployment, save changes or native-algorithm claim",
    "G1 and compound-literal gaps remain open; genuine fixtures and paired comparisons remain zero"
  ]
}
```
