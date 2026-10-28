# Cloud Linux M1 preparation — proposed, not allocated

ROOT owns environment selection, source custody, execution allocation and acceptance. This packet prepares one focused qualification; it does not start a cloud task, transfer files, spend, change credentials or authorize execution. Preserve the deployment, live-save and new reference-run holds.

## Exact source and evidence

- Candidate: `m1-connected-custody-candidate`, branch `codex/m1-connected-custody-20261025`, commit `9319f5792f2e0cc210141ed892e4e1e58a7b7a5d`, tree `16c82fc51cfa63eea56ed0c3fa26a90aa268e51e`. Fresh local `git status --short --untracked-files=all` was empty on 2026-10-28. Recheck before staging and at the receiver.
- `Cargo.lock` SHA-256 `91187678e8611b967ba454d3b87602a9fdbda7b3e254a09d286bc9fa72a3e49e`; `rust-toolchain.toml` SHA-256 `a7d35f3e26d9baf14ecde68ce351d45696a0d2e40b6792f27cfe3bb700430ac0`.
- Existing source acceptance: `M1_CONNECTED_CUSTODY_FORMAT_ROOT_ACCEPTANCE-20261025.json`; feature, cases and limits: `m1-connected-custody-candidate/docs/handoffs/M1_CONNECTED_ACCEPTANCE.md`. Source review is not native execution evidence.
- The candidate is not contained in any locally known remote-tracking branch. The source export is in Library as `libfile_c5f410c664308191a03df7c09dfedbc1`, SHA-256 `3d688004fc916d3d7f55ae5b3d7656603b60ef696510607df17580aeecdf1ce9` (reported by the coordinating chat). Materialize it in the receiving environment and verify the actual bytes. This export excludes the unrelated original logo and is not a full Git checkout; its archive hash binds the supplied export to the recorded local commit and tree. Do not copy credentials or Minecraft reference material.

## Environment contract

Use an isolated ephemeral `x86_64-unknown-linux-gnu` environment. Before installing or running tests, record platform/kernel/architecture, free disk and memory, network policy, exact source and lock identities, toolchain and component identities, dependency provenance, and the private source-transfer and evidence-return paths. ROOT must allocate the single compiler/cache owner, time, memory, disk and output bounds; check provider and local storage. The historical local VM limits are context, not an automatic cloud allocation.

The checked-in toolchain selects Rust 1.99.0, the GNU target, Cargo, clippy and rustfmt. Provide an authenticated, hash-verified OpenSSL 3.5.9 shared build in an absolute user-owned prefix and set `IRONLEAF_OPENSSL_359_PREFIX` for the build. The existing build script requires `include/openssl/opensslv.h` containing the version marker and `lib/libcrypto.so`; this marker is not provenance. Verify actual library identity and loading, with no fallback to system OpenSSL. Preserve Cargo.lock and make the locked dependency set available in a supported local registry/cache; actual Linux dependency closure is not established. Record all tool/artifact hashes and licenses. Prepare setup in the environment's supported configuration, not by weakening authentication or copying the VM-specific systemd/UID/guard mechanism without review.

The current setup helper only acquires and inspects five archives; it does not install them or build OpenSSL. Local VM rustc/GNU receipts do not establish what is present in the receiving cloud environment. The earlier cloud assessment recorded a parent-reported pin `5c30cbe7a8687c942c11af979ffa7b7fc7a66d34` on 2026-10-20; current environment version, mounted source, provider capacity and transfer access are unverified. No environment-discovery capability was exposed by the available Codex project/thread tools during this preparation.

`cloud-m1-setup.sh SOURCE_ARCHIVE FRESH_EMPTY_SETUP_DIR` is a proposed Linux setup. It verifies the exact source archive size and SHA-256 and safely extracts it into a new owned directory, then checks Cargo.lock. It pins the six retained official archive byte counts and hashes, installs Rust into the owned directory, builds shared OpenSSL 3.5.9 with one job, and fetches Cargo.lock dependencies for later offline testing. The complete setup has not been executed. A local archive-extraction probe passed; an independent focused source review passed for the archive verifier only. It needs Python 3.8 or later, exclusive ownership of the setup and extracted source directories throughout use, existing GNU build prerequisites, sufficient capacity and HTTPS access to the Rust, OpenSSL release and Cargo dependency hosts. ROOT must review/admit its remaining setup execution, runtime linkage and network policy for the chosen runner. Successful OpenSSL installation alone does not prove that the later Rust test executable resolves the intended shared library; verify actual linkage. No credentials, privileged system installation or service changes are prescribed.

## Proposed focused test contract

Subject to ROOT's fresh exact-command admission, run `ironleaf-playtest-host` library tests with `native-http`, locked dependencies, one compiler job and one test thread in debug and release. Select each exact fully qualified case separately and require exactly one executed test, with no ignored or empty result:

```text
survival_session::controlled_connection_tests::controlled_checkpoint_reconnect_tests::m1_connected_cancelled_borrow_checkpoint_reopen
survival_session::controlled_connection_tests::controlled_checkpoint_reconnect_tests::m1_connected_failed_output_checkpoint_reopen
survival_session::controlled_connection_tests::controlled_checkpoint_reconnect_tests::m1_connected_retained_temporary_preserves_uncertainty
```

Proposed command shape for each name and profile, to be frozen by ROOT (not run here):

```text
cargo test --locked --offline -j 1 -p ironleaf-playtest-host --lib --features native-http [--release] <fully-qualified-name> -- --exact --test-threads=1 --nocapture
```

`[--release]` denotes two separate invocations, with the flag absent for debug and present for release; it is not a literal argument. First establish actual case registration and names, then require six successful one-test results. Perform separately admitted affected strict Clippy and exact-path format checks; retain raw logs, counts, first failure and fixture custody. Do not replace failed tests with default-feature or empty runs. Normal test fixtures must use isolated disposable roots, never live saves. Do not run the Minecraft reference.

## Next decision and limits

1. ROOT verifies the receiving environment identity and whether it supports an isolated executor, Library materialization, network/dependency access and sufficient storage; update this packet with actual observations rather than assuming the old pin remains current.
2. Materialize and verify the private archive, and freeze the setup, dependencies and six test invocations under a fresh bounded allocation. Any chargeable execution remains subject to the user's required spending approval.
3. Only after admission, install/verify dependencies, run the scoped checks and return exact source/environment identity and raw results. Separate component tests from native server runtime, authentication, real-client and vanilla parity evidence.

The production guarded runtime has additional PID 1, paths, capabilities, seccomp and cgroup requirements in `rewrite-team-20261025/reports/15-linux.json`; a managed test container passing the above does not establish that runtime contract. DB7 remains closed and dormant fauna/villagers remain inactive.
