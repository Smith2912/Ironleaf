## Description

Original item-cost placement stages inventory and target-world candidates before either owner changes. Authority, revision, geometry, exact stack/item/count, target expectation, accounting and reserved notices preflight before a direct commit without returned errors. Conflicts/no-change never debit items. Ordered partial checkpoint receipts remain explicit; in-memory returned-error atomicity adds no disk/crash guarantee.

A bounded serial queue now observes current owners after earlier joint commits, retains original intents and per-request revision metadata, and returns failed action proposals inline for fresh retry. Whole admission reserves result storage before effects. Later failures preserve earlier successes. Host item/shape policy remains independent from wire claims; authentication stays fail-closed, vanilla parity unverified and M23 unrun.

## Validation

Four-team independent source/fixture review found no remaining behavioral correction. Formatting/check, offline two-job all-target compilation, --no-run fixture linking and warnings-denied Clippy passed. Twenty new bodies across M31/M32 compile only, none execute;376 total,375 Windows-enabled plus one Unix-only. Missing fixture import corrected before M31 compile; M32 scoped enum-size allowance avoids postcommit failure allocation. No runtime, installs, credentials, Railway change, main merge or agent-opened PR.

> This description was drafted by an AI agent (Codex, GPT-6).
