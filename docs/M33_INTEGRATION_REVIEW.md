# M33 integration review

Four-team source review covered body ownership/limits, exact AABB contact, readonly
inspection, joint wrapper, nine fixture bodies and every existing scoped large
error allowance. A moved fixture error was corrected to borrowed matching before
final compilation. No production behavior correction was required. Source asserts
face/edge/corner policy, self/other overlap, missing/explicit-empty geometry, invalid
boxes/caps, extreme signed coordinates, work gates, stale actor/world evidence,
notice retry and revoked authority after occupancy.

Formatting/check, offline all-target checking, --no-run fixture linking and
warnings-denied Clippy passed with Windows Rust 1.97.1, two jobs and incremental
compilation disabled. Nine new bodies compile only: 385 authored total,384 Windows
enabled and one existing Unix-only body. No geometry, test, helper, filesystem
scenario, callback, provider, runtime, network, auth or game/oracle executed.

See M33_RETAINED_SIZES.md for enforced value/count ceilings and
M33_COMPILER_SIZE_REPORT.md for exact installed-target compiler widths and fixed
alloca inspection. Object budgets and finite authored call depth do not prove OS
stack headroom, allocator recovery, crash/disk atomicity or runtime acceptance.

The next connected safe slice is serial occupancy-gated placement dispatch. Each
request must capture current aggregate/world revisions after earlier commits,
retain original intent and failed action proposal, and reserve all result storage
before effects. It must have its own retained-row/count budget. M34 drafts remain
outside Cargo/Git until this milestone's separate publication is verified.

Original host body/item/shape policy establishes no vanilla parity. M23 source
remains unchanged and all artifacts unrun; all-target linking rebuilt the existing
executable (see M34_ARTIFACT_RECONCILIATION.md). Authentication stays fail-closed;
recovery/loading remain unsupported.
Existing ordered persistent partial receipts remain explicit. No installs,
dependencies, credentials, Railway changes, main merges, releases or agent PRs.
