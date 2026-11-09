# Shared items qualification control preparation

Exact source 872ea9d850a25fddd9195c31bd94c7e17f197349; tree 9328396e335fbf52a472963d58b5ce9c8c37d5fa. Preparation only: ROOT owns staging, branch, publication and fresh job admission. No inherited admission or automatic retry.

Inventory: 1514 exact source blobs. All 57 reviewed changed blobs match ROOT shared-items-v1/SOURCE_MANIFEST.json; all 72 embedded FILES pins match the inventory. All 71 prior pinned paths are retained, plus the newly reviewed cipher-cutover source file. The 78 exact selected rows preserve all 59 prior package/manifest/feature/executable/name bindings and append 12 SURVIVAL renderer, two ROOT renderer and five ENTITIES default cases. Matrix: integration29 default +28 renderer, host14 shared-play, auth7 standalone default. Each must discover exactly one named case before exact single-thread execution. Ignored, failed, zero, extra or disordered selected cases refuse.

Twenty mandatory sequential phases (the prior14 remain an ordered subsequence):
1. supervision-models: full Linux Python mock suite, at least88 tests, zero skips, required smoke/binding/full-suite/budget tests.
2. bootstrap: pinned Rust1.99.0/rustfmt/clippy; locked fetch for root, native-offline and standalone auth manifests.
3. integration-default-check: root integration --lib with strict warnings.
4. integration-renderer-check: same plus shared-snapshot-renderer.
5. host-default-check: root host --lib.
6. host-shared-check: same plus shared-play.
7. affected-tests: all78 exact rows; per-command ceiling1200s, clipped by the pre-native group deadline.
8. affected-clippy: integration+host --all-targets, features ironleaf-integration/shared-snapshot-renderer,ironleaf-host/shared-play, -- -D warnings.
9. affected-format: integration+host+playtest-host -- --check.
10. auth-clippy: standalone auth manifest, default --all-targets -- -D warnings.
11. auth-format: standalone auth manifest -- --check.
12. full-workspace-tests: cargo test --workspace --all-targets --locked --offline -j1; maximum300s.
13. full-workspace-doctests: cargo test --workspace --doc --locked --offline -j1; maximum60s.
14. full-renderer-tests: cargo test -p ironleaf-integration --lib --features shared-snapshot-renderer --locked --offline -j1; maximum90s.
15. full-workspace-clippy: cargo clippy --workspace --all-targets --locked --offline -j1 -- -D warnings; maximum150s.
16. full-workspace-format: cargo fmt --all -- --check; maximum15s.
17. full-workspace-release-build: cargo build --workspace --release --locked --offline -j1; maximum250s.
18. native-build: retained pinned OpenSSL3.5.9 build, make-j1.
19. native-install: retained install_sw; upstream OpenSSL tests are not run.
20. native-typecheck: root playtest-host --lib --features native-http --locked --offline -j1.

Every Cargo command binds the exact SOURCE manifest. All check/test/clippy/build commands use --locked --offline -j1. Format commands bind the manifest and -- --check. All build/test commands before native use retained -Dwarnings. The separate auth workspace/lockfile retains its dedicated gates and is not selected through root -p. No duplicate full host-feature test: cfg(any(test,feature=shared-play)) already exposes the shared module in unit tests; host dev-dependency enables integration renderer. Explicit feature library checks and affected feature strict lint remain required.

The three full test phases verify closed stdout against recorded bytes/hash, exact libtest counts and completed summaries: no failures, measured cases or filtered cases; nonzero passed total. Empty targets are allowed within a nonempty complete suite. Only the named existing ignored60s railway wall-clock test may remain ignored, and its exact name is reported separately from passed cases. Default workspace doctests must contain exactly15 passing compile-fail cases and no runnable or ignored example; the eight native-http module compile-fail examples are feature gated and not covered. No --all-features, --ignored, --include-ignored, server executable, reference executable or cargo run. Full all-target tests exclude doctests, hence the separate mandatory gate. The three auto-discovered examples use default test harnesses, not harness=false; export_snapshot_observation contains four pure render/path-validation tests. Their example mains are not executed by the test harness. Doctest compile-fail success is API/type refusal evidence, not runtime execution. Zero-test crate targets do not imply zero-test overall acceptance.

SURVIVAL tests compose original V2 model/store/guard producers, conservation/refusal/rebase/checkpoint/resume with simulated output completion. ENTITIES tests compose synthetic peer publication with original ground/pickup guards and scripted head transfer. ROOT tests exercise original earned-credit/roster/ack model behavior. The selected host24/25 uses scripted transports. Local test temp files, the existing scripted5.05s keepalive sleep and adversarial local deadlines are not live sockets, native authentication, physical closure or client acceptance. The final native check only compiles the library, with rpath RUSTFLAGS rather than strict warnings; no strict native lint or runtime claim. Required-feature native/controller binaries stay disabled in default workspace tests/lint/release build; building a binary is not executing it.

Resource contract: one future fresh-branch job after ROOT review/admission,45m outer/40m step,2340s work+60s settlement. Pre-native phases share START+1380s. Entering native requires at least960s remaining work (900s native plus60s work margin); native phases share900s from entry and never pass START+2280s. Every phase's existing ceiling is clipped by group/global remaining time. Estimated allocations are unmeasured; expanded full workspace/release/doctest fit is unproved. No required phase may be skipped, selector reduced or unchanged retry started to fit. A failed budget/cap gate leaves later phases visibly unrun.

Owned ephemeral8GiB includes source plus debug+release targets/toolchain/OpenSSL/temp; evidence32MiB,512MiB free-disk floor,512MiB admission memory/128MiB stop floor. Retain one owned target directory, incremental disabled and dev/test debug0, single build/test thread, sanitized build environment and no color. Source1514 bookends, exact source/command binding, stop confirmation, both EOFs and reader/output closure are mandatory. Saved full-suite counters distinguish passed/ignored tests and are bound to closed raw logs. No uploads/cache/artifact/Packages, paid fallback, new resource, deletion, settings/retention change, local Rust build, source copy or new worktree. Existing cache is preserved and excluded from bundle inventory. Simultaneous debug/release/native storage fit is unproved and subject to existing cap without cleanup.

ROOT must perform independent exact committed-byte pin closure and fresh sole-job/source/provider/local storage/included-compute admission. Prior capacity facts and prior14phase PASS are historical/source bound, not expanded qualification. All20 phases must pass on the frozen source before reporting these default full-source gates complete. Ignored tests, native runtime/features, client behavior, generation parity, deployment/save/reference/factory actions and four existing holds remain outside qualification.

Scoped source lint treatment: six function-scoped #[expect(clippy::result_large_err, reason)] attributes retain complete host owners/guards on refusal. Global -D warnings and all gates remain required; successful lint remains qualified by those six explicit expectations. No broad new suppression.
