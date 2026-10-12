# M91 compile/link evidence — image and runtime UNBUILT/UNRUN

This evidence applies only to source commit
`900bf8b1463cf8c52292642b6439ff55b5105cd2`, tree
`3a506c071cfcbdb016607d5843b0b7aea2485187`, whose parent is exact M90
`7af0a06c48bea2d45f46c413cf7577c1d183f882`. It records local compilation,
linking and static ELF metadata inspection. It does not qualify an image,
controller execution, startup, listener, native/auth path, account, world or
client.

## Tool and check identity

- Rust: `rustc 1.99.0 (b940084d7 2026-09-28)`, x86_64 Linux.
- Cargo: `cargo 1.99.0 (5f94df478 2026-08-27)`.
- Jobs two, incremental disabled, lockfile enforced and offline mode used.
- Workspace format, default all-target check and Clippy with `-D warnings` passed.
- Guarded-launch binary check and Clippy with `-D warnings` passed using the
  existing explicit `/workspace/tooling/openssl-3.5.9` link input with vendoring
  disabled.
- Outer-controller binary check and Clippy with `-D warnings` passed.
- Python syntax compilation, Dockerfile no-`RUN` assertion and Git whitespace
  check passed.
- Independent source/custody/provenance rereview approved the exact source before
  this evidence record was added.

No test target was compiled or run. No produced binary or native library was
executed. Docker, controller, startup, listener, authentication and network paths
were not invoked.

## Exact release-link artifacts

The guarded binaries were release-linked with
`-Wl,-rpath,/opt/ironleaf/native/openssl-3.5.9/lib`. The controller was linked in a
separate target without that image-native RPATH.

| Artifact | Bytes | SHA-256 | Static ELF observation |
|---|---:|---|---|
| `ironleaf-playtest-host` | 7,880,248 | `ce936b8568edadf4c608b75ef8b5b5f024d60c88ebd26d14f7ba7efca62ec39d` | ELF64 x86-64; exact protected RUNPATH; needs `libcrypto.so.3`, `libgcc_s.so.1`, `libc.so.6`, loader |
| `ironleaf-playtest-supervisor` | 634,320 | `89a7734852cd018112b54e459f55a55c22ef7c3652f5a149fe1405f21e8c3dda` | ELF64 x86-64; exact protected RUNPATH; needs `libgcc_s.so.1`, `libc.so.6`, loader; no `libcrypto.so.3` |
| `ironleaf-playtest-controller` | 662,912 | `7653a42bc4be240550c58bb8630b2fc586c89dd3dde00aa47b439d99e131b9f1` | ELF64 x86-64; no RPATH/RUNPATH; needs `libc.so.6`, loader, `libgcc_s.so.1` |

These are local ignored build outputs. They are not packaged artifacts and are not
authorized for execution or deployment.

## Concrete build blocker

The complete external third-party notice bundle accepted by `--notices`, including
its exact `SHA256SUMS` inventory and `CARGO_LOCK_SHA256` binding, is absent from this
workspace. Therefore `prepare-context.py` was not run, no protected context was
assembled, no Docker build was attempted, and no image ID or package-provenance
digest exists. OpenSSL 3.5.9 inputs being present does not remove this blocker.

The remaining source/build, runtime-validation and actual-launch prerequisites are
kept separately in `M91_PROTECTED_PACKAGE_HANDOFF.md`. The later closed failure
request is exactly `M91_CLOSED_STARTUP_FAILURE_PLAN.md` and remains wholly UNRUN.
