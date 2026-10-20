# Unadjusted normalization and explicit sampler composition

Source `958b004fdb7f1b0c26d972007cab38b0e1d13e6c` on `codex/unadjusted-normal-sampler-20261020`, direct parent `fc52f5b7bc0f7e910e1977b77daf3bdd10230326`. The new original wrapper connects immutable UnadjustedNormalizationPlan metadata to the existing NormalOctave/SuppliedNormalNoise implementation using explicitly supplied Perlin pairs. It derives the factor exclusively from the plan and performs no new scalar arithmetic.

Exact product delta: [unadjusted_normal_sampler.rs](../../../crates/ironleaf-world/src/unadjusted_normal_sampler.rs), [16 public tests](../../../crates/ironleaf-world/tests/unadjusted_normal_sampler.rs), and one export in [lib.rs](../../../crates/ironleaf-world/src/lib.rs). This note is the only fourth path. Existing numeric, Perlin, octave and normal-noise modules, their interfaces, Cargo dependencies/lock, output owners and live/recovery paths are unchanged.

## Retained reference and compatibility boundary

Consulted the canonical [index](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_INDEX.md) and [manifest](https://github.com/Smith2912/Ironleaf/blob/d6f9e6215f13c33ccc7f6d81c1ca5135aa65eca4/docs/SERVER_REFERENCE_MANIFEST.json), the received [constructor finite facts](https://github.com/Smith2912/Ironleaf/blob/76bf16959fc508d96348ce31a610e6bf6bf968a8/docs/handoffs/worldgen/20261020/normalization-G1-local-reference-facts-20261020.json), and retained [normal-noise facts](../../ORIGINAL_NORMAL_NOISE.md) before composition. The constructor packet is8132 bytes, SHA-256 `e20e8f855765ee0968847b60144298bfa8ebbb10e2bec93a25460a4164642e39`. It identifies same-list target derivation before factor use. The existing sampler evidence establishes explicit first/second pair construction and delegates its coefficient/sample arithmetic; those modules are reused unchanged.

Retained NormalNoise identity is private reference commit `70d6596173e53d4191e0b815ccc6f1af45bda098`, path `reference/26.3/src/net/minecraft/world/level/levelgen/synth/NormalNoise.java`,17979 bytes,SHA-256 `882fe80e15247ff9b7314212ee3a4b3b93800c3a99f99f8acfb5aad0dba42d1c`, previously verified through the private connector. No new foreign-body/JDK read, source transfer, worksheet, JVM/reference run or new reference behavior is claimed. Existing exposure/provenance remains preserved.

This wrapper qualifies original composition only. G1 concrete collection/Head/map/traversal and source-to-binary links remain open. A tagged pair does not prove the states' native origin. Legacy, adjusted-modern/half-power normalization, range, RNG/seed/named-stream selection and terrain generation remain excluded; genuine fixtures and paired comparisons remain0. Historical predecessor documentation describes its earlier milestone; this note records only the new fixed unadjusted binding.

## API and order contract

| Interface | Contract |
| --- | --- |
| `UnadjustedNormalSampler::from_plan(&plan, &[SuppliedPerlinPair])` | Two arguments only; no caller factor, external coefficients, mode or new parameter factory |
| `SuppliedPerlinPair` | Original source-slot tag plus explicitly supplied first/second validated Perlin states; source tag is not retained position or octave index |
| Admission | State length<=32; plan retained count<=32; exact state count; every retained record present and every source tag equal in retained-record order before allocation/normal arithmetic |
| Construction | Materialize existing record metadata in fixed32 slots; fallible temporary Vec capped32; pass each stored frequency/amplitude with the supplied first/second states to unchanged NormalOctave::new; delegate plan-derived factor and ordered octaves to unchanged SuppliedNormalNoise |
| Ownership | Return owned fixed plan/sampler metadata only after success; clone of the existing plan is fixed-storage; never mutate/retain caller inputs mutably |
| Inspection | Read-only plan, bounded layer coefficients and counts; no mutable sampler/factor setter |
| Sampling | Direct sample/sample_xz delegation; existing NormalNoiseError and flat layer indices preserved, including empty and zero-weight paths |

Sparse plan tags must name original slots, e.g.[0,2,3], not compressed[0,1,2]. Duplicates, reordering and foreign tags refuse rather than sorting, ignoring or rebuilding states. Tags verify ordering metadata only; the first/second state values and provenance remain explicitly caller selected.

Factory errors are StateLimit, PlanLimit, StateCount, MissingRecord, StateOrder, AllocationCapacity and unchanged delegated Noise. Complete tag admission precedes allocation and octave assembly, so a later bad tag wins over an earlier record's delegated float-weight refusal. PlanLimit/MissingRecord are defensive invariant paths unreachable from the current safe public immutable plan constructor; no malformed-plan injection or numeric-owner change was added. A valid normalization plan may still be outside the existing sampler's finite float-weight domain, and that delegated refusal is retained.

No new factor multiplication, reduction, cast, wrapping, interpolation or sample arithmetic is implemented. The only new work is bounded metadata/order validation, state copying and composition. Construction uses a temporary capped Vec because the unchanged normal helper accepts a contiguous octave slice; it is dropped after delegation. Actual allocation-failure injection and RSS measurement were not performed.

## Validation

All checks were sequential, installed Rust1.99.0, locked/offline Cargo, existing cache, process-local auto-install disabled, one compiler job and one test thread, each bounded1200 seconds. Fresh owned target logs show current-source debug/release compilation. Source hashes/mtimes and lock remained unchanged; no fetch, install or persistent settings change occurred.

| Check | Terminal result |
| --- | --- |
| Focused debug | 16 passed,0 failed |
| Focused optimized release | 16 passed,0 failed |
| World lib/integration regressions | 262 passed,0 failed,0 ignored across23 groups; includes16 new tests, not an additional unique total |
| World all-target check | PASS |
| Strict world all-target Clippy | PASS -D warnings, existing safety lints preserved |
| Scoped formatting | PASS on exactly three changed product paths, skip_children=true |

Tests cover empty/all-omitted plans; state cap/count; sparse tags versus retained and octave indices; duplicate/reordered/foreign tags; complete-order-before-delegated-error precedence; delegated NonFiniteWeightCast; established unit-factor literal and zero-origin Perlin fixture; explicit sparse delegate assembly at deterministic3D/planar points; first/second field ordering;32 pairs/64 layers; signed zero and underflow records; zero-weight scaled-coordinate errors; and input/prior-result preservation.

The zero samples and unit factor reuse established original fixture expectations. Nonzero sample equality against the existing explicit delegate is a wiring/metamorphic assertion, NOT an independent numeric/native oracle. No sample bits were generated from this wrapper to become expected literals. The unproved compound numerical fields remain open. Self-review found no known blocker; independent integration review remains pending. Existing interfaces were sufficient, so no ambiguity requiring a numeric-owner edit arose.

## Immutable check receipt and slot release

The full original source/check receipt below is retained at `/workspace/normal-sampler-validation-958b004f/qualification-final.json`: **17265 bytes**, SHA-256 `10b5f7e247685d1f5e4e44dbb76074f81f1a6a3a8a1d5ff0e9e7ae6b11d6568f`. Raw logs remain at the owned paths with exact hashes; this note carries complete small metadata without claiming a raw-log upload. No binaries are committed.

All six owned check processes exited0, were reaped and checked absent. **Slot one released; zero owned jobs.** Any further checks require fresh integration allocation. No live/recovery/release/save action occurred.

```json
{
  "schema": "ironleaf-unadjusted-normal-sampler-qualification-v1",
  "source_commit": "958b004fdb7f1b0c26d972007cab38b0e1d13e6c",
  "dependency_base": "fc52f5b7bc0f7e910e1977b77daf3bdd10230326",
  "branch": "codex/unadjusted-normal-sampler-20261020",
  "source_pins": [
    {
      "path": "crates/ironleaf-world/src/unadjusted_normal_sampler.rs",
      "bytes": 4643,
      "sha256": "13830ecd0f07c3015f806e33218ac7cd6627b99b92a07eaf6768f7b8c10934dc",
      "mtime_ns": 1792470109912312116,
      "git_blob": "c229de45f775547d5bcd605f1b8b7debeb4652ae"
    },
    {
      "path": "crates/ironleaf-world/tests/unadjusted_normal_sampler.rs",
      "bytes": 10527,
      "sha256": "9f50151cddf268f22c637c57a45465d3cd5acec303f2088466210356554bc157",
      "mtime_ns": 1792470109916312111,
      "git_blob": "97468f1b623fbf13698128054adf315ebf3e07e2"
    },
    {
      "path": "crates/ironleaf-world/src/lib.rs",
      "bytes": 9019,
      "sha256": "b03d322f6a5e8407406a61e9e9af782f5255461dc8aabafd08487b73b1008b30",
      "mtime_ns": 1792470109893852079,
      "git_blob": "81965d3d29913e0e8da5ab931c73958733960ad9"
    },
    {
      "path": "crates/ironleaf-world/src/normal_noise.rs",
      "bytes": 4800,
      "sha256": "d07786664df527ccc04b4c55150e166311928434a85cf661855611f5d55b9bb5",
      "mtime_ns": 1792469969127872474,
      "git_blob": "0d84132c55ddcfe68ea2fc1e4020588705162bf8"
    },
    {
      "path": "crates/ironleaf-world/src/noise_octaves.rs",
      "bytes": 6446,
      "sha256": "a0c6d2fc2d07e5d67a96833c6ff87ed611126e020bc89371035830509bb73e1b",
      "mtime_ns": 1792469969127872474,
      "git_blob": "ffee02567ead2aa347decd9ccc2592acffecfd10"
    },
    {
      "path": "crates/ironleaf-world/src/perlin_noise.rs",
      "bytes": 5667,
      "sha256": "740366aa9ed36ad50bdd3fa40818934b567a62630c15a440f0804bbaace9ed55",
      "mtime_ns": 1792469969127872474,
      "git_blob": "0687b9532b7fca2da81e40baaca03f212a566192"
    },
    {
      "path": "crates/ironleaf-world/tests/normal_noise.rs",
      "bytes": 13361,
      "sha256": "597c11c8c9319c88265ef213da074e9261a4c0b0f12c3db501f707591f78f1b4",
      "mtime_ns": 1792469969129030361,
      "git_blob": "53a701739b0c7a5add5fd650fbe12df7f58c9f9f"
    },
    {
      "path": "Cargo.lock",
      "bytes": 42248,
      "sha256": "0ca57ca7411d152f91746b5b10df0336a0c0329fc4e7041d027b36b4205cf532",
      "mtime_ns": 1792469969086850121,
      "git_blob": "8271f9536186e8ab174e763762edf080e6e5c76c"
    },
    {
      "path": "crates/ironleaf-world/src/unadjusted_normalization.rs",
      "bytes": 4924,
      "sha256": "b2093db64f45c6896139be784f0394f04dd0b98408951e27125248ec95e75798",
      "mtime_ns": 1792469969127872474,
      "git_blob": "6c6c8aabf640eeef7f61bc8d91d78674ced47ce5"
    },
    {
      "path": "crates/ironleaf-world/src/unadjusted_parameters.rs",
      "bytes": 1182,
      "sha256": "0b2a2e1967254d0dc5c4396f47f2d1e782aacf69e76856ca1bc0b90d692881b5",
      "mtime_ns": 1792469969127872474,
      "git_blob": "5af92b50b38082fff9734a6462ef6197f88e4eb0"
    },
    {
      "path": "crates/ironleaf-world/src/amplitude_plan.rs",
      "bytes": 4763,
      "sha256": "d8ca43e5fe30ca419e7660bf0c0093b6f8503646169142bdf20f7ad1b218110d",
      "mtime_ns": 1792469969127763032,
      "git_blob": "0f2f1c9c195dfc2a9116d0505503d96c36c3cb0f"
    },
    {
      "path": "crates/ironleaf-world/src/compensated_sum.rs",
      "bytes": 2291,
      "sha256": "9d169794a9e2f4046e1da1dbf4b4fdec9933c932b45731b6d6556b15e660834f",
      "mtime_ns": 1792469969127872474,
      "git_blob": "21b7cbb155c061ff99beabec7f22c9ae8ce7f106"
    },
    {
      "path": "crates/ironleaf-world/src/normal_deviation.rs",
      "bytes": 2641,
      "sha256": "90d5be68fff15ab80e38bc87ea36a7c4f9061469668c66a2a9eca120cf8cf6e9",
      "mtime_ns": 1792469969127872474,
      "git_blob": "a564e13890fe86a27f4d0c8d1e677c7032fcc3e2"
    },
    {
      "path": "crates/ironleaf-world/src/normal_factor.rs",
      "bytes": 1865,
      "sha256": "fc6b4efc48d6fbe4f84b8cc8af820cc8e7e5c06e0d05ca46fa2dac13d6ad3abb",
      "mtime_ns": 1792469969127872474,
      "git_blob": "a3624e998aea6e1da2c44aee5b4345ddb736637e"
    }
  ],
  "review": {
    "self_review": "two-argument factory consumes immutable qualified plan metadata and explicit tagged Perlin pairs; source-slot retained order fully admitted before bounded temporary Vec allocation and delegation; no new scalar arithmetic or caller factor; copies owned plan and delegates sample errors flat",
    "independent_review": "PENDING integration review",
    "reference_first": "retained index/manifest, constructor finite-fact packet and original normal-noise/perlin evidence consulted; exact NormalNoise identity retained; no new reference behavior claim or duplicate foreign-body/JDK study",
    "interface_ambiguity": "none: existing plan getters, NormalOctave and SuppliedNormalNoise sufficient; no numeric interface change needed"
  },
  "checks": {
    "focused-debug": {
      "passed": 16,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "focused-release": {
      "passed": 16,
      "failed": 0,
      "ignored": 0,
      "groups": 1
    },
    "world-regressions": {
      "passed": 262,
      "failed": 0,
      "ignored": 0,
      "groups": 23
    },
    "all_target_check": "PASS",
    "strict_world_all_targets_clippy": "PASS -D warnings",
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
        "/workspace/normal-sampler-validation-958b004f/target",
        "-v",
        "--test",
        "unadjusted_normal_sampler",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-normal-sampler",
      "pid": 19432,
      "started_utc": "2026-10-20T04:22:10.660437+00:00",
      "elapsed_seconds": 1.2716302871704102,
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
          "path": "/workspace/normal-sampler-validation-958b004f/focused-debug.stdout.log",
          "bytes": 1203,
          "sha256": "cb860354adfdb684e38c35015990f31780628e4a923a931bf2b77881cbaa354d"
        },
        {
          "path": "/workspace/normal-sampler-validation-958b004f/focused-debug.stderr.log",
          "bytes": 3276,
          "sha256": "fc174e3124af1410e08bdaa1603f24dbe86c2e1d0eaab32ce090965fd2da14de"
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
        "/workspace/normal-sampler-validation-958b004f/target",
        "-v",
        "--release",
        "--test",
        "unadjusted_normal_sampler",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-normal-sampler",
      "pid": 19651,
      "started_utc": "2026-10-20T04:22:11.932574+00:00",
      "elapsed_seconds": 1.772130012512207,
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
          "path": "/workspace/normal-sampler-validation-958b004f/focused-release.stdout.log",
          "bytes": 1203,
          "sha256": "cb860354adfdb684e38c35015990f31780628e4a923a931bf2b77881cbaa354d"
        },
        {
          "path": "/workspace/normal-sampler-validation-958b004f/focused-release.stderr.log",
          "bytes": 3084,
          "sha256": "6103ab0df7061c48ccf6b3d739cdfcefcc8761c4559a59045fffd3176ab50549"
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
        "/workspace/normal-sampler-validation-958b004f/target",
        "-v",
        "--lib",
        "--tests",
        "--",
        "--test-threads=1"
      ],
      "cwd": "/workspace/Ironleaf-normal-sampler",
      "pid": 19714,
      "started_utc": "2026-10-20T04:22:13.705092+00:00",
      "elapsed_seconds": 5.392765760421753,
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
          "path": "/workspace/normal-sampler-validation-958b004f/world-regressions.stdout.log",
          "bytes": 20779,
          "sha256": "fcf5dd623abeb3568a88914f3af5e6089036c66e16388bf840a9c31658391779"
        },
        {
          "path": "/workspace/normal-sampler-validation-958b004f/world-regressions.stderr.log",
          "bytes": 26722,
          "sha256": "2c5ccae7babcbcb1cd24e59c0f0f2594738e2abd29ba01bace3a03a37e785405"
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
        "/workspace/normal-sampler-validation-958b004f/target",
        "-v",
        "--all-targets"
      ],
      "cwd": "/workspace/Ironleaf-normal-sampler",
      "pid": 21235,
      "started_utc": "2026-10-20T04:22:19.098313+00:00",
      "elapsed_seconds": 2.028282642364502,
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
          "path": "/workspace/normal-sampler-validation-958b004f/all-target-check.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/normal-sampler-validation-958b004f/all-target-check.stderr.log",
          "bytes": 27894,
          "sha256": "88ae7ea713e4d1b5b300a46fe8260eb23e145dcfd4786ce9b96b7bb691856256"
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
        "/workspace/normal-sampler-validation-958b004f/target",
        "-v",
        "--all-targets",
        "--",
        "-D",
        "warnings"
      ],
      "cwd": "/workspace/Ironleaf-normal-sampler",
      "pid": 21342,
      "started_utc": "2026-10-20T04:22:21.126979+00:00",
      "elapsed_seconds": 2.278697967529297,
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
          "path": "/workspace/normal-sampler-validation-958b004f/strict-clippy.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/normal-sampler-validation-958b004f/strict-clippy.stderr.log",
          "bytes": 30156,
          "sha256": "bb891b90ca643a9bf058517d5db743f91936ebc711634557c82634928c664034"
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
        "crates/ironleaf-world/src/unadjusted_normal_sampler.rs",
        "crates/ironleaf-world/tests/unadjusted_normal_sampler.rs",
        "crates/ironleaf-world/src/lib.rs"
      ],
      "cwd": "/workspace/Ironleaf-normal-sampler",
      "pid": 21432,
      "started_utc": "2026-10-20T04:22:23.406081+00:00",
      "elapsed_seconds": 0.03221487998962402,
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
          "path": "/workspace/normal-sampler-validation-958b004f/format.stdout.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        },
        {
          "path": "/workspace/normal-sampler-validation-958b004f/format.stderr.log",
          "bytes": 0,
          "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        }
      ]
    }
  ],
  "compiled_artifacts": [
    {
      "path": "/workspace/normal-sampler-validation-958b004f/target/debug/deps/libironleaf_world-71f8e7c5591b4a6b.rlib",
      "bytes": 5501746,
      "sha256": "a442a4cbfedc77312f19ede532e47ccc34b1d81ceefa9b1c2c243caa7b844840"
    },
    {
      "path": "/workspace/normal-sampler-validation-958b004f/target/debug/deps/unadjusted_normal_sampler-05ea08285d737f4a",
      "bytes": 9673360,
      "sha256": "56ff1b76558ae915edf4cc85a56e137b669706b5d81b6b24c27a6a0bb6011ed4"
    },
    {
      "path": "/workspace/normal-sampler-validation-958b004f/target/release/deps/libironleaf_world-a18de7c2e94d82ba.rlib",
      "bytes": 702216,
      "sha256": "aa44cf2e70e10948b49db5073d403708418c3473fc521115885c0737974cef95"
    },
    {
      "path": "/workspace/normal-sampler-validation-958b004f/target/release/deps/unadjusted_normal_sampler-916d28b436ba3480",
      "bytes": 1158864,
      "sha256": "0a63adaca136cb9a5c0a50e87e0583726d8825eecabb76377277dcfb49912087"
    }
  ],
  "source_hashes_and_mtimes_unchanged": true,
  "numeric_and_original_noise_helpers_unchanged": true,
  "cargo_lock_unchanged": true,
  "dependency_fetch_or_tool_install": false,
  "all_owned_jobs_stopped": true,
  "compiler_slot_one": "RELEASED; zero owned jobs",
  "scope_limits": [
    "fixed unadjusted plan domain only; explicit Perlin-state provenance remains caller-owned",
    "source_index tags prove original-slot ordering only, not native state origin or RNG routing",
    "nonzero sample equality to existing delegate verifies wiring, not independent numeric/native oracle; unproved compound bits remain unasserted",
    "temporary octave Vec is capped32 and fallible; allocation failure injection/RSS measurement not performed",
    "G1 concrete stream and binary links open; no legacy/half-pow/range/seed/terrain integration; genuine fixtures/comparisons0",
    "no live, recovery, deployment, release or save action"
  ]
}
```
