## Description

Adds ironleaf-host, a bounded original operator application library connecting
create/load/edit/checkpoint/unload/status to world simulation and host persistence.
Exact ASCII input is validated in full under byte/line/command limits before any
action. Actual command and result capacities are fallibly reserved first. Accepted
commands then run serially, preserving indexed errors and simulation failure/conflict
events; the batch is not transactional and later explicit actions still execute.

The caller keeps lifecycle ownership on every return. No finish command, implicit
save, dirty discard, retry, process exit, CLI or network entry point exists. Dirty
unload and blocked finish retain M7 policies; Windows unconfirmed checkpoint durability
still keeps dirty state. Source fixtures connect raw operator input to edit/save/
discard/reload, without claiming Minecraft commands, packets or vanilla storage.

## Validation

Four-team production/fixture review completed without an open blocker. Nine crates
and 144 Windows-enabled test functions compile/link with --no-run; 145 are authored
including a Unix-only source fixture. Formatting, offline two-job all-target checks
and clippy passed. The documented scoped finish size-style exception remains.
No tests, filesystem scenario, operator command, server/client/oracle or automated
join ran. No dependencies/installs or deployment changes. Main/baseline branches
and existing local changes remain preserved; human opens PRs and owns runtime tests.

M7 was published separately. Next M9 connects a bounded two-chunk session and ordered
cross-boundary edits with independent per-chunk checkpoints. COMPLETENESS.md identifies
unresolved Java connection/login/configuration/play/worldgen contracts and acceptance.
Supported profile selection stays disabled. This original library tree must not be
merged as an ordinary compatibility fix or deployed over the separate fork baseline.

> This description was drafted by an AI agent (Codex, GPT-6).

## Latest M9 review slice

Adds bounded two-chunk ownership, ordered cross-boundary edits, independent checkpoint reports and original frame-to-session routing. Includes exact-source packet evidence ledger and worldgen algorithm/data requirements. Nine crates;153 authored test functions,152 enabled on Windows compile/link only. No tests/runtime checks ran. Java26.3 schemas, worldgen and gameplay remain unimplemented; human opens PRs.
