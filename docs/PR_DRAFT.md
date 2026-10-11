## Description

Original Rust Ironleaf foundation on an isolated rewrite branch; nine library crates
separate wire/NBT parsing, candidate Java state, world, simulation and original storage.
The old fork remains the separate main/review/Railway baseline.

M12 adds socket-free bounded stream ownership to M11's opt-in Java26.3 status candidate.
Fragmented/coalesced bytes are admitted all-or-none; whole-frame processing budgets,
staged candidate state and exact retained-output credit prevent duplicate consumption
under backpressure. Partial acknowledgements retain whole-frame credit until completion.
Normal EOF/pong drains queued output; malformed/truncated/fatal input discards owned
queues without rolling back earlier accepted frames or externally acknowledged bytes.

JAVA_CONNECTION_ROADMAP maps the concrete evidence/security/registry prerequisites
for independently authored login/configuration/play. No IDs, crypto parameters or
registry rights are guessed. No generated data or implementation is imported; derived
candidate provenance and original strict matching/ordering/echo policies remain explicit.
No sockets, authentication, compression/encryption, login/transfer, configuration/play,
worldgen or supported release profile exists. Runtime acceptance remains absent.

## Validation

Four-team source review completed. Nine crates,183 authored test functions,182 enabled
on Windows compile/link with --no-run; one Unix-only fixture is source-only. Formatting,
offline two-job all-target compilation and clippy passed with incremental disabled.
No tests, transport callbacks, sockets, clients/servers/oracle, filesystem scenarios,
operator actions, installs or deployment ran. Main/baseline refs and old local work
preserved; human opens PRs and owns runtime acceptance.

M12 is separately published before M13 socket-free bounded callback-driver integration.
This replacement must not merge as routine fork cleanup or deploy over the baseline.

> This description was drafted by an AI agent (Codex, GPT-6).
