# Ironleaf cloud execution handoff — proposed single package

The existing cloud runner is `01a182cc-4c53-72e2-ba1b-7627b28f902d` (last observed idle). It is an execution location for the existing Ironleaf team, not a new integration owner. ROOT retains integration, shared module exports, factory, dispatch, merges and release; the protocol specialist retains protocol leaf ownership and the designated qualification owner reviews its work. All ownership must be freshly confirmed before editing.

## Smallest current source handoff

The runner previously verified and extracted the approved source export of commit `9319f5792f2e0cc210141ed892e4e1e58a7b7a5d`, archive SHA-256 `3d688004fc916d3d7f55ae5b3d7656603b60ef696510607df17580aeecdf1ce9`. The newest clean local protocol worktree `observation-seam-candidate` is commit `6bb2cbc7ab43787c518d6ddab37dd5668220fd8c`, tree `25c02e878db925ec9a3b4e23a91d49c066a790fc`; this commit is not in locally known remote-tracking branches and has not been proven present on the runner. Existing transfer branch `codex/cloud-m1-9319-20261028` contains the earlier export, not this successor.

Prepared local binary-capable patch `P03-9319-to-6bb2.patch`, 61,564 bytes, SHA-256 `c056d32c51a47dc2f47f69e295094479e20088964a1373d810c072ec503113d8`. It contains precisely four paths: new `crates/ironleaf-java/src/finite_native_bindings.rs`, new `crates/ironleaf-java/src/binding_observation.rs`, the two-line export delta in `crates/ironleaf-java/src/lib.rs`, and new `crates/ironleaf-java/tests/finite_native_bindings.rs`. `git apply --check` passed locally against the clean 9319 checkout. It has not been transferred or applied in cloud. Do not present the patched export as a Git checkout or as commit `6bb2`: verify the original archive, patch hash and each resulting file against locally recorded hashes before calling it an equivalent source tree. Preserve the setup and captured test artifacts rather than overwriting the existing 9319 evidence tree.

The four exact Git blob byte SHA-256 values at 6bb2 (LF-normalized bytes) are:

| Path under `crates/ironleaf-java/` | Bytes | SHA-256 |
| --- | ---: | --- |
| `src/finite_native_bindings.rs` | 18,038 | `8f277242da07ed58371a3ea70db24cebe91a8834941db60fe8bb6fb93df39f1b` |
| `src/binding_observation.rs` | 16,635 | `5887a4d58bea77cfcfdb79b12c80c085179896a5b3ea4916ef6f988ec17677eb` |
| `src/lib.rs` | 1,307 | `834b538385759c9419e9b09136af8f5ae1cc357b4f19a2b9ef504f3f78f409e9` |
| `tests/finite_native_bindings.rs` | 23,584 | `4cfa9deb63b7754cd8c7e458cfb52da8704fe66290502bafa29934c4c69adbef` |

Library consumer materialization failed twice with a hosted-app network error; do not retry blindly. The private GitHub transport branch is available, but permission to create or push another branch must be established for that exact transfer; the earlier grant concerned the three-file 9319 transfer branch. No new push is performed by this handoff. If an already supported private transfer is available, use its normal file receipt and verify destination bytes. Do not transfer Minecraft reference material, secrets, live saves, caches or unrelated work.

## Other work custody

The 6bb2, ca6a and 9319 worktrees were clean at this check. The roughness worktree `normal-native-spaghetti-roughness-candidate` is now clean at `e92811b61bf435a4930cce03dd5a972089ca3d96`, a formatter-output successor to `26515f52`; the older checkpoint describing seven dirty files is stale. This does not establish roughness parity or authorize moving that work. The checked `native-survival-host-actions-candidate` is also clean. Other worktrees were not comprehensively audited; retain their owners and do not claim there is no uncommitted work elsewhere. In particular, no global stash, reset or copy of another owner's work is authorized.

## Proposed next implementation package

**Owner:** existing protocol/registry specialist, using the existing cloud runner solely as its execution environment; ROOT owns integration. **Reviewer:** existing qualifier or an independently assigned reviewer. Do not assign concurrently to another editor.

**Base:** exact 6bb2-equivalent source as verified above. **Exclusive implementation allowlist:** `crates/ironleaf-java/src/configuration_exchange.rs` and `crates/ironleaf-java/tests/configuration_exchange.rs`. No `lib.rs`, manifest, assembly, factory, session pipeline or reference-source edits. ROOT owns any later adapter/export.

**Outcome:** add a bounded, read-only same-owner *planned configuration output comparison* seam using the exchange's existing owned output, suitable for detecting distinct content even when byte lengths match. The API and tests must explicitly distinguish planned bytes from effective resource identity, negotiated or acknowledged configuration, transport receipt and client state. Preserve the current negotiation gating: no disclosure or publication of hidden data before its existing phase permits it. Preserve partial-output behavior, bounded work and no mutation on refusal. The package must not synthesize a cryptographic fingerprint, prove initialized facts, wire resident identity, change `qualified_controlled_bindings()` or activate native entry. Before implementation, the owner should confirm whether an existing method already fulfills the exact comparison; if so, reuse it and avoid duplicate API.

**Acceptance examples:** equal-length but different eligible output must not compare equal; equivalent planned bytes in the same allowed context compare equal; early/invalid phase and differing plan/context refuse without mutating offsets or state; existing partial-write and negotiation tests remain applicable. Require independent review, affected focused tests and scoped formatting/lint only, locked/offline one job and one test thread. Bind commands, timeout, memory, output and storage limits to the actual runner before execution. Previously accepted six M1 scripted custody cases are not repeated.

This package offers a comparison building block only. A real initialized-fact producer, effective outgoing configuration identity and same-owner resident/profile binding remain missing; the factory continues to refuse. Do not run vanilla/reference targets, touch live saves, deploy or provision paid infrastructure.

## Runner continuity

Runner previously reported Debian 13.6, Rust 1.99.0, OpenSSL 3.5.9 and locked dependency setup, 16 GiB aggregate memory and four CPU quota; those are historical observations, not current-state proof. Its owner stated that future workspace persistence is not guaranteed. Before dispatch, verify same workspace and toolchain/hash, available capacity, source and exclusive cache ownership. If the runner has expired or source transfer remains unavailable, preserve the local patch and report the precise blocker rather than create a second environment or duplicate setup. The full six case logs and manifest are retained locally in `M1_CLOUD_EVIDENCE_VERBATIM-20261028.txt`; full raw build logs were not supplied.
