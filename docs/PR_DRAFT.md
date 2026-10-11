## Description

Original Rust Ironleaf replacement in an isolated branch. Nine library crates
separate bounded wire/NBT parsing, opt-in Java candidate state, original world/
simulation and storage. The old main/review fork and Railway baseline are preserved.

M14 connects fixed-slot transport custody to the status candidate. Checked aggregate
logical input/output/scratch/frame reservations and one bounded transient builder
precede allocation. Round-robin sweeps share global/per-owner work credits and
rotate full-cycle starting opportunities. Stale generations reject; failed admission
returns transport. Cancellation reports owned discard and explicit closed retirement
returns transport once. No callbacks are introduced outside caller-driven sweeps.

Derived schema provenance and original policies remain documented. No full release
profile, login authentication, compression, encryption, configuration, play or lawful
registry mapping is enabled. Next bounded login codecs fail closed at security gates.

## Validation

Four-team source review; formatting, offline two-job all-target compilation,
--no-run test-source linking and clippy passed.203 authored test functions,202 Windows
enabled; one existing Unix-only fixture remains source-only. No tests/callbacks,
sockets/server/client/oracle/gameplay, auth requests, credential generation,
filesystem scenarios, installs, new dependencies, deployments, merges or agent PRs.
Human opens PRs and owns runtime acceptance. Logical bounds are not exact heap/time
quotas; fairness/liveness and compatibility remain unverified. This replacement
must not deploy over the baseline or merge as routine fork cleanup.

> This description was drafted by an AI agent (Codex, GPT-6).
