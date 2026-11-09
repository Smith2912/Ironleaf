# Receipt, ACK, Play and recovery control preparation

Exact source e4cabcc87aa239e04453e735737d3f47cbc2d60f; tree 3657b875498338a10d330bab4c996417af8dab9c. This is preparation only: ROOT owns Git staging, branch, publication and any job admission. No automatic retry or inherited admission.

Source inventory: 1509 exact Git blobs. All 51 reviewed changed blobs match the retained FINAL_COMMIT_SOURCE_MANIFEST.json; all 66 embedded FILES pins match source inventory, including standalone auth Cargo.toml and Cargo.lock. The 59 exact selected rows retain the prior 25 package/feature/executable/test bindings, plus 13 integration, 14 host (13 new plus affected legacy stage regression), and 7 pure auth cases. Matrix: integration24 default +14 renderer, host14 shared-play, auth7 standalone default. Each must discover exactly one named test before exact single-thread execution; ignored/failed/zero/extra/disordered cases refuse. The final successful write crossing deadline case remains selected. Tests model original owners and scripted transports; no real socket/client/reference execution or authentication/retirement acceptance is inferred.

Fourteen mandatory phases, sequential and all under the whole-step deadline:
1. supervision-models: Linux Python mock suite, zero skips, required smoke/binding tests.
2. bootstrap: pinned Rust1.99.0 with rustfmt/clippy; locked dependency fetch for root, native-offline and standalone auth manifests.
3. integration-default-check: root manifest, integration --lib, strict warnings.
4. integration-renderer-check: same plus shared-snapshot-renderer.
5. host-default-check: root manifest, host --lib.
6. host-shared-check: same plus shared-play.
7. affected-tests: all59 exact rows, separate manifest/feature matrix; maximum1200s, limited further by remaining work time.
8. affected-clippy: root integration+host --all-targets with ironleaf-integration/shared-snapshot-renderer,ironleaf-host/shared-play, -- -D warnings.
9. affected-format: root integration+host+playtest-host, -- --check.
10. auth-clippy: standalone scratch/auth-admission-candidate/Cargo.toml, default --all-targets, -- -D warnings.
11. auth-format: same standalone manifest, -- --check.
12. native-build: retained pinned OpenSSL3.5.9 build, make-j1.
13. native-install: retained OpenSSL install_sw; no upstream OpenSSL suite.
14. native-typecheck: root playtest-host --lib --features native-http.

All check/test/clippy commands bind their exact SOURCE manifest, --locked --offline -j1; cargo/target/temp homes stay in owned ephemeral storage. The auth manifest has its own workspace/lockfile; it is not selected via root -p. Its default pure tests/lint need no native-http feature. Native RUSTFLAGS provide rpath without strict warnings: no strict native lint or native runtime claim. Formatter manifest commands use -- --check.

One future fresh-branch job only after ROOT review/resource admission: 45m outer,40m step,2340s work plus60s settlement. Phase maxima are clipped by remaining work; completion/fit has not been measured for this source. Required phases may not be skipped or selectors reduced to fit. Owned ephemeral cap8GiB; evidence32MiB;512MiB free-disk floor;512MiB admission-memory/128MiB stop floor; exact1509 source bookends plus both EOFs, readers/output closure and confirmed stop required. No cache/artifact/Packages upload, paid fallback, retention/settings changes, local build/cache/new worktree, source copy, reference/runtime/server/save/client/factory action. Four existing holds remain; no cache deletion.

Before any ROOT job admission: fresh included compute margin for at most$0.27 plus minute rounding, private repo/sole run/automation branch absence/exact source availability, provider storage facts and local log floor/headroom. Displayed allowance may lag; no paid usage permission. Source branch is workflow-free. Publication and final Git-byte pin review are ROOT operations. No full release/full workspace/final alpha, generation parity or real-client acceptance claim.

Scoped source lint treatment: this reviewed candidate declares six function-scoped #[expect(clippy::result_large_err, reason)] attributes on the exact host APIs retaining complete owners/guards on refusal. A future affected-Clippy pass is qualified with these six explicit expectations; global -D warnings and all selected gates remain in force. Successor execution must establish expectation fulfillment.
