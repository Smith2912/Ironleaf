## Description

M19 adds original bounded authoritative actor custody over resident point movement
and atomic inventory transfer. Private owner/slot/generation handles reject stale
and foreign actors; admission rejection returns incoming inventory intact. Both
operations preflight exact revision and checked successor. Returned failures retain
position, inventory and revision; successful blocked movement still advances revision.
Retirement returns owned state once. Handles are trusted host selectors and confer
no network identity or permissions. World checkpoints do not persist actors.

## Validation

Independent source review, formatting, offline two-job all-target compilation,
--no-run fixture linking and clippy passed.259 authored test functions,
258 Windows-enabled; one Unix-only source. Six new fixtures compiled and never ran.
No callbacks/tests/runtime/network/authentication/filesystem scenarios, new
dependencies, installs or deployment. Main/review/old fork/Railway remain preserved.
Original movement/terrain and permission/persistence/release gaps remain explicit.
Human opens PRs and owns runtime acceptance. M20 intent work is separate and unexported.

> This description was drafted by an AI agent (Codex, GPT-6).
