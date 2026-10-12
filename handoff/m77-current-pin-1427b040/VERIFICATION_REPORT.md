# Ironleaf M77 current-pin compile-only verification

- Date: 2026-10-12 UTC
- Source commit: `1427b04040af77c35c10e3c016ed60e4127bc0c7`
- Source tree: `29d2b881e2581a7a4f489563335180fa5cca7037`
- Environment: Daybreak Blue
- Result: **compile-only verification passed after a minimal lock metadata repair**
- Runtime executed: **false**

## Input verification

The current-source candidate was recovered losslessly through its Library text fallback. The complete text contained 530 lines and 2,170,062 bytes; SHA-256 was `2d89f59e7651c9942b112ef2d82b82ad165d65cfdab486b9554cde0356cea44a`. Decoding produced the original 1,627,148-byte archive with SHA-256 `84157f9aba63beeb93a7c6694fe38363f0230104c6d2849d5a2ab379d0a58e67`.

The independently fetched detached commit and candidate snapshot matched for all 672 recorded Git entries, including file bytes, SHA-256 values, and Git object IDs.

The reviewed vendor archive was 41,127,615 bytes with SHA-256 `e820c03c14b424867a85e6ac8932513f9e25f127c977de0c2dd03fd0c0544b2b`. Its ZIP structure was safe, all 11,376 catalogued files and eight provenance files matched their recorded sizes and hashes, and all 161 packages were present.

Both compile lockfiles referenced the same 161 reviewed registry packages with no missing package or checksum mismatch. The original auth lock exactly matched `provenance/consumer-auth-Cargo.lock`.

## Lock repair

The supplied lockfiles initially failed closed under `--locked`. Offline regeneration in a disposable copy showed only three missing current workspace path-dependency edges:

- `fixture/Cargo.lock`: add `ironleaf-session-service-candidate` and `ironleaf-nbt`.
- `scratch/auth-admission-candidate/Cargo.lock`: add `ironleaf-nbt`.

No registry package, version, source, or checksum changed. The minimal repair was applied only to the extracted working copy; the original candidate archive and fallback text remain unchanged.

Repaired lock hashes:

- Worker: `3ed9e0e4114e287cc0dc7949469b36c87bf3181f98d0f430c71cf14463d599f3`
- Combined: `80617e3ee352ddc229fd99d8b9ee8a14d110590bfb507f025ee711ba6d41ba98`

## Compile-only results

All commands used isolated clean targets, `--locked`, `--offline`, at most two jobs, and incremental compilation disabled.

| Step | Result | Elapsed | Receipt artifacts |
|---|---:|---:|---:|
| Worker build | passed | 66.938 s | 240 |
| Worker Clippy, warnings denied | passed | 49.413 s | 147 |
| Combined test compilation, `--no-run` | passed | 73.798 s | 238 |
| Combined Clippy, all targets, warnings denied | passed | 46.822 s | 147 |

Both receipts record `runtime_executed: false`, unchanged lock hashes, complete source-input binding, command lines, environment/toolchain metadata, logs, and emitted artifact hashes.

- Source-input count: 376
- Source-input manifest SHA-256: `1e8beae69dc1f0daf1e2814c413737dd95b08e42cdf5ed2bbc08653ed1583304`
- Worker receipt SHA-256: `c2ab95149b41310983afac4f1063113dfba317799524400fd30508e7f5ec2674`
- Combined receipt SHA-256: `282fc5b6b3535f97ef6172e0bff6342461e2e36558cbd26cb81189f3ac2b6eb7`

## Independent static review

- The server control thread retains its first exception in `STATE.fatal`, sets the stop signal, is joined with a bound, and the final path refuses success when a fatal error exists.
- Compile recipes remove prior recipe targets, enforce locked/offline operation, bind source and lock hashes, record outputs, and never execute the emitted binaries.
- The case contract contains exactly 22 unique cases: 9 retained, 9 adapted, and 4 superseded.
- The package review regenerates its inventory and execution-input manifest from current files and fails closed when required inputs are missing.

The package manifest remains correctly **incomplete**. Static review reported:

- Missing `fixture/cfb8.so`
- Missing `fixture/qualified-worker`
- Missing `fixture/qualified-ignored-receiver`
- Review manifest SHA-256: `e29c49257370ee0f2b73428e827b00e1ad5a5d8413768840c82a606bdf405845`
- Generated inventory SHA-256: `85d4960a14947e5c95896636b2348406ea8f18f9100a641ccd9c6bce2b314b81`

No runtime fixture, container, native/auth test, server, image, deployment, admission opening, merge, or branch push was performed. This receipt is compile-only evidence; runtime qualification remains a separate later phase.

## Build provenance versus runtime qualification

The successful compile recipes did emit the two Rust objects needed by the later fixture, but they were deliberately staged under neutral build-only names and were not copied into the launcher's `qualified-*` paths:

| Intended package path | Build-only object | Bytes | SHA-256 |
|---|---|---:|---|
| `fixture/qualified-worker` | `worker-build-only` | 66,526,024 | `f225b9b42a6227b6e65814ee72233b9555fbf72508acf37d5654cc5a6c043e6b` |
| `fixture/qualified-ignored-receiver` | `ignored-receiver-build-only` | 71,819,200 | `b81ce7ff97258ac1d63107033d06404bcc77e1f4e5de4bdc7e8afc463da41e0f` |

The ignored receiver identity is the test executable emitted by the combined `cargo test --no-run` step and contains the source-defined ignored receiver entry. This establishes build provenance only.

`fixture/cfb8.so` was outside Cargo's graph. Its reviewed C source was compiled separately without execution using warnings-as-errors, PIC/shared output, optimization, and immediate binding/RELRO linker policy. The neutral `cfb8-build-only.so` is 15,456 bytes with SHA-256 `1be165f991ea891e4a5ff25926b62e22ba58538f736d29c2a6e385276e7312ef`. Static inspection found only the intended `cfb_init`, `cfb_update`, and `cfb_known_answers` exports; it depends only on libc.

Static ELF inspection confirmed both Rust binaries use the pinned OpenSSL runpath, immediate binding, and no defined-symbol collision with the qualified `libcrypto.so.3`. The build-provenance audit SHA-256 is `1a029c7e80ed6c05a3e45fb0e91119119cc1a25947ffb5cf6d344d86d484c11f`. It explicitly records `runtime_executed: false`, `runtime_qualified: false`, and that qualified package paths were not populated.

### Smallest remaining qualification plan

1. Independently review the exact three build-only object hashes, their compile receipts, repaired lock diff, C compiler command, static ELF audit, and the exact loader-image inputs. Acceptance: no unresolved provenance, unexpected dependency, initializer, runpath, symbol-interposition, or loader-input mismatch.
2. After review, copy the exact accepted bytes to the three expected package paths and regenerate `REVIEW_INPUTS.json`. Acceptance: `complete: true`, exact source pin, expected hashes, and no missing inputs. This is packaging admission, not runtime qualification.
3. In a separately authorized runtime phase, run the bounded closed fixture using those exact manifest-bound bytes. Acceptance: all 22 case receipts, expected 19 native RSA and 27 fixture EC key counts, fatal latch clear, all control/worker threads and children reaped, all three domains removed per case, watchdog bounds honored, and no unreviewed input/hash drift.
4. The four superseded cases still require production-path replacement drivers before current-source runtime qualification can be considered complete. Acceptance: configuration, play, keepalive, checkpoint/resume, real session nonce custody, quiescence, and final disconnect are exercised through exact reviewed `SessionPlan` reservations.

The launcher does not need an already runtime-qualified binary merely to begin qualification. It needs independently **reviewed build artifacts** admitted into a manifest. Runtime qualification is the evidence produced afterward and must remain separately labeled.

## Independent approval and final source package

A separate reviewer independently inspected the exact binaries, compile receipts,
lock changes, C compiler receipt, vendor/input inventories, current-pin
constructor audit and loader identities without executing generated code.
The reviewer approved exact-byte packaging of all three inputs strictly as build
provenance, not runtime qualification.

The approved bytes now occupy their expected package paths. Manifest schema 2
reports:

- `complete: true`
- `completeness_scope: exact build-provenance inputs only`
- `build_provenance_complete: true`
- `runtime_executed: false`
- `runtime_qualified: false`
- no missing inputs

The manifest SHA-256 is
`d0a03521edafb209117b08f4f598c9475d2c48cdda5f3a723bf27f4760dcc2a7`;
the generated inventory SHA-256 is
`841c09381e7abffdf9bfa8dadfcb732c527469e8d2cfa3ccae88fcb0870d34f0`.

## Superseded-case replacement source

A compile-only `production_replacement_drivers` module now constructs the exact
production configuration, bootstrap and predeclared `SessionPlan` through
`ironleaf-playtest-host` for four distinct replacement contracts:

- full configuration/play/keepalive/checkpoint/final-disconnect flow;
- early configuration input refused before Play;
- pending-output transport fault with terminal world handback/checkpoint;
- same-nonce bounded encrypted continuation through quiescence/disconnect.

The refreshed locked worker build and Clippy passed with this module and its
path-only dependency metadata. This is preparatory driver source, not case
coverage. The four old cases remain superseded and uncounted until separate
runtime drivers produce the required production-path observations.
