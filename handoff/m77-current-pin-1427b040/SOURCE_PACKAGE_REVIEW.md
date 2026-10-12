# M77 current-source candidate review

Target: commit `1427b04040af77c35c10e3c016ed60e4127bc0c7`, tree `29d2b881e2581a7a4f489563335180fa5cca7037`.

This is a source/package candidate. It is not a runtime qualification artifact. No fixture, container, image, server, native/auth test, or deployment was run.

## Completed source/package work

- Preserved the recovery ZIP unchanged at SHA-256 `a215e391278ca6f45a3b8d72b9b29ab870d40745e8f2b5d7e10e3fd4607e595c`.
- Staged an independent source snapshot and verified all 672 Git entries against the current commit. `CURRENT_PIN_TREE.json` binds every Git object, size, and SHA-256.
- Added fail-closed `REVIEW_INPUTS.json` generation. The launcher requires `complete: true` and the exact current commit before it can start.
- Wrapped the server control thread so its first exception is retained in `STATE.fatal` and triggers fixture shutdown.
- Replaced shared-target/non-locked compile recipes with isolated clean target directories and `--locked` for every Cargo command. New receipts bind commands, selected environment, toolchain, complete source hashes, lockfile before/after hashes, logs, and emitted artifact hashes.
- Replaced active stale inventory data with generated evidence. Old `ca8bf7e...` binary/audit records remain clearly quarantined under `fixture/legacy-ca8bf7e-evidence/`.
- Updated `PendingSocketLogin::new` use for current `ListenerSessionOwner` custody.
- Classified the recovered 22 cases: 9 retained lower-level contracts, 9 requiring current ownership/deadline adaptation, and 4 superseded by the production playtest/session pipeline. See `fixture/CASE_CONTRACTS.json`.

## Independent findings

1. The candidate is intentionally non-runnable. Its manifest is `complete: false` because `fixture/cfb8.so`, `fixture/qualified-worker`, and `fixture/qualified-ignored-receiver` do not exist in the recovered archive.
2. Compile-only validation cannot start because the reviewed offline vendor directory `/workspace/ironleaf-reference-results/safe-rust-wrapper-20261011/vendor` is absent. The installed Cargo cache does not contain resolvable `socket2` source, and network access is unavailable. The recipe refuses rather than reuse the historical shared target.
3. Four old cases cannot qualify the current source even after compilation: `diag-full`, `diag-early-ack`, `diag-pending-rst`, and `encrypted-continuation`. They require new production-path drivers for configuration, play, keepalive, checkpoint/resume, real session nonce custody, quiescence, and final disconnect.
4. The remaining nine adapted cases have a current constructor-level update, but their full planned-cutover and bounded-session behavior still requires compiler review and new exact reservations once offline dependencies are restored.
5. The existing 12-second per-case guardian remains suitable for the retained admission-only cases. A new production-session suite needs separately reviewed auth and whole-session clocks up to the current 10/30-second plan bounds; silently stretching the old guardian would contradict its recorded containment contract.

## Exact unblock sequence

1. Restore the reviewed vendor tree at the recorded path or provide an equivalently reviewed immutable vendor bundle with a new receipt.
2. Run `python3 compile-worker.py` and `python3 compile-link-m77.py`. These are compile-only recipes and use isolated targets.
3. Resolve compiler findings against public current APIs, then implement the four superseding production-path drivers and exact `SessionPlan` reservations.
4. Re-run `package-review.py`; it must produce `complete: true` only after all three newly built binary inputs are present and reviewed.
5. Review `REVIEW_INPUTS.json`, its hash, compile receipts, generated inventory, and static native audit before considering any separately authorized runtime phase.
