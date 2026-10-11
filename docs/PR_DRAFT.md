## Description

Adds an explicit one-resident lifecycle around original host persistence and edit
checkpoints. Load/create reject resident replacement before disk access. Ordinary
unload refuses dirty state; explicit discard reports dropped RAM and never deletes
or rewrites disk data. Blocked finish returns the complete lifecycle and writer
lock for caller recovery, without a new allocation. Rust drop/process termination
remain caller responsibility; must_use is not a persistence guarantee.

Stale checkpoint, corrupt data and I/O failures preserve resident ownership and
existing host error distinctions. Windows unconfirmed checkpoint durability keeps
dirty state and still blocks ordinary unload. This is an original library workflow,
not Minecraft gameplay, vanilla storage or a runnable Java server. Completeness
now identifies exact connection/login/configuration/play/worldgen evidence gaps.

## Validation

Four-team implementation/independent source review completed. Eight crates and
133 Windows-enabled test functions compile/link without execution; one additional
Unix-only fixture remains source-reviewed. Formatting, offline two-job all-target
check, --no-run test linking and clippy passed. A scoped result_large_err exception
on finish preserves allocation-free return of the whole blocked owner. See
VALIDATION.md for findings and limits. No test, filesystem scenario, server/client,
or oracle ran. Main, baseline branches/local changes and Railway stay separate.
Human opens PRs and owns runtime acceptance. M8 bounded native operator commands
follow directly; unsupported release profiles stay disabled.

> This description was drafted by an AI agent (Codex, GPT-6).
