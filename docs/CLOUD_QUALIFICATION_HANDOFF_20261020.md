# Qualification continuation: cadence repair

First read the owner's reference-first index and manifest from private branch
`codex/reference-first-guidance-20261020`, commit
`55331382113787f95046f3745ded44bb0dbe9192`, under `docs/SERVER_REFERENCE_INDEX.md`
and `docs/SERVER_REFERENCE_MANIFEST.json`. Read current ownership from the parent
before editing or starting a compiler. Do not replace this task's source with the
saved cloud environment's old default commit `5c30cbe7`.

## Exact source and historical checks

Checkout the verified remote branch `codex/live405-cadence-repair-20261020` in
private repository `Smith2912/Ironleaf` (ID 1403846530). Checked code commit:
`1569d91c75b0b429f03c3657b17bca56c4a3215f`. A later documentation-only handoff
commit carries this document and the original receipts. Its `crates`, `scratch`,
`Cargo.toml` and `Cargo.lock` Git objects must equal the checked source objects
listed in the qualification seal before relying on the historical checks.

The exact checked code passed Windows Rust 1.99.0 offline/locked single-job:

| Check | Result | Original process |
| --- | --- | --- |
| Full workspace tests | 1599 passed, 0 failed, 1 ignored, 205 groups | 15760, exit 0, stopped |
| Strict workspace/all-target Clippy | Passed, warnings denied | 16240, exit 0, stopped |
| Workspace/all-target compilation check | Passed | 3560, exit 0, stopped |
| Format check | Passed | 41944, exit 0, stopped |
| Diff whitespace check | Passed | 42940, exit 0, stopped |

See [the minimal original evidence manifest](qualification/cadence-20261020/MANIFEST.json)
and [the Windows qualification seal](qualification/cadence-20261020/live405-cadence-Windows-final-1569-20261020.json).
All original process receipts and three incremental independent reviews are
included. Raw logs remain in the local coordination workspace with byte/hash
catalogs; they are reconstructible from the pinned source and are not claimed
uploaded. There is no essential nonreconstructible input requiring an invented
Library transfer ID. Credentials, live saves, reference source/JARs, assets and
build caches are excluded.

Earlier failures remain historical evidence: the genuine four framed REDs at
5473faad; an obsolete ResourceMode immediate-correction expectation in 92cc;
strict lint failures from explicit drop/expect/panic usage. The reviewed updates
retain their assertions and fail-closed coverage. None of those failures is
silently relabeled a pass. The last source successor changes only test fixture
error propagation; no production kernel or allowance changes there.

## Next concrete assignment

1. Verify the exact remote/source objects, clean worktree, installed compiler,
   locked dependency availability and reference route in the actual receiving
   environment. Keep automatic dependency installation off. Return a concrete
   missing dependency/access blocker instead of guessing a Windows path.
2. Obtain a compiler allocation from local ROOT before starting. The prior
   qualifier released its Windows slot with zero active checks. Cloud survival
   has a separate allocation; global maximum remains two. Do not duplicate the
   sole Linux operator or start unallocated Rust/reference jobs.
3. Qualify the exact source on Linux: full workspace tests, strict lint,
   formatting, compilation and the project's required native/release profiles.
   Run the explicitly ignored bounded 60-second Railway60 test under its
   approved limits. Preserve each actual process outcome. It is UNRUN at the
   Windows pin, as are native/release checks; no Windows OpenSSL workaround or
   installation was performed here.
4. Investigate platform or current-source failures before changing anything.
   Preserve actual shared-driver time, bounded queue/query/output controls and
   typed same-owner mining proof. Extend bounded native diagnostics for selected
   held class, elapsed dig/server time, tick debt and refusals if assigned. The
   existing joined yard test is not the complete gather/craft survival loop.
5. Send exact commit, independently reviewed changes, source/check receipts,
   limitations and deployment prerequisites to the existing release owner.
   Obtain final review before proposing any release action.

Local source implementation freezes after the parent receives the verified
private push and explicit stop-at-handoff acknowledgment. Do not run a duplicate
continuation before the parent-created cloud task accepts ownership. The parent
alone creates the replacement; this document is not task-creation authority.

## Ownership and release gates

Local ROOT chat `01a15207-287d-7dc1-87f3-59ede6a8aa72` remains the sole release,
Railway, live session and save custodian. Prior local qualification chat:
`01a15653-fa88-7f51-81df-787d02871412`. Fifteen source/test paths are allocated
by the three included allocation records. `session_diagnostics.rs` is allocated
but not changed. Preserve other owners' branches and edits; cloud survival must
not edit this worktree's host dispatcher concurrently.

The authoritative accepted integration branch remains
`codex/native-survival-integration-20261019` at c2040608 as the last coordinated
observation. The inactive policy candidate 93892d89 and ROOT session-custody
candidate 9750cde5 are separate from this 405-based repair. The gameplay owner's
private C3d branch was frozen at 185017f2 for its own cloud checks. Refresh
ownership and refs with ROOT before any later composition; do not merge these
unqualified components into the live repair merely to bundle them.

The last live source is 405f4c2c92b8c78ef65086bbf79cde3f457f1f9a, deployment
cb194edb-9299-4fe1-8f94-dc1d3478c140. Actual player acceptance FAILED. This repair
is not deployed. ROOT preserved generation 5 after the failed playtest; any newer
live data supersedes that point-in-time backup and the older generation 4
transfer. No schema/reset/migration or world/inventory refill is introduced.
There is no fresh-world fallback. Fresh save and connection evidence, separate
Railway approval, verified startup/world/inventory and actual player acceptance
remain required before inviting reconnection.

The private reference is 26.3/protocol 777/world 5023/Java 25, repository
`Smith2912/minecraft-server-reference`, pin
`70d6596173e53d4191e0b815ccc6f1af45bda098`, prefix `reference/26.3/src/`.
Prefer the existing authenticated pinned-file connector for read-only study;
verify access there. No new download, decompilation, foreign implementation
import, reference upload or vanilla run is authorized by this handoff. The V5
attempt is consumed. Genuine worldgen comparison coverage remains separate from
synthetic fixtures, compilation and numeric tests; coordinate with its sole owner.
