# Original ordered operator runner

`runner::run_commands(&mut HostLifecycle, &[HostCommand], maximum_commands)`
borrows a caller-owned lifecycle. It checks the whole command count, then
fallibly reserves the actual result count before invoking any lifecycle action.
It never reserves a configured maximum unrelated to the supplied count. Empty
batches are valid under a zero command cap. Count/reservation errors return
`RunError::CommandLimit`/`OutcomeCapacity` before mutation or host I/O.

Accepted batches execute serially in caller order and produce one `CommandResult`
per command, indexed from zero. A lifecycle error is retained in that command's
result and later commands continue. Earlier successful commands are not rolled
back; this is explicit per-command processing, not whole-batch atomicity.

`run_input(&mut lifecycle, input, CommandLimits)` calls the bounded parser on the
complete input before running any command. Invalid later lines, input/line/count
policy failures and parser reservation errors reject the batch before actions.
Parser failures are `RunError::Parse`, including its own command-limit error.
Result reservation also precedes all actions after successful parsing. No valid
prefix runs when the rest of input fails validation.

## Command outcomes and ownership

`status` reads resident metadata only, without host I/O or checkpoint capture.
Create/load report success only after the lifecycle accepts the operation.
Edit returns `Edited(BlockEvent)` for every accepted simulation event, including
conflicts and world-write failures; those are not converted into false applied
successes or dropped. Lifecycle edit preflight errors remain command errors.

Each explicit checkpoint freshly captures a prepared token, then calls the
existing checkpoint coordinator. Durability reports remain visible; uncertain
directory durability leaves the editor dirty. Explicit unload forwards exactly
RequireClean or DiscardDirty. There is no implicit creation, load, save, unload,
finish, retry, executable entry point or background service. The lifecycle is
neither consumed nor replaced on any return. The caller remains responsible for
handling resident state, dirty finish and publication uncertainty.

Host blocking I/O, trusted stable root assumptions, allocation limitations and
rename uncertainty are inherited from the earlier host/edit/lifecycle contracts.
A command can perform internal I/O or allocation and fail after a prior command
succeeded; preflight concerns runner/parser rejection before the batch starts.
Panics, process-wide OOM and termination do not promise a complete result vector
or retained process state. Repeated caller runs have no global quota or timeout.

## Evidence and provenance

Four independent source-only fixture bodies describe ordered continuation after
NoResident and dirty-unload errors, zero-entry write failure as an Edited event,
conflict retention, fresh checkpoint generation, conditional durable/unconfirmed
unload behavior, explicit discard and clean reload. They describe direct whole-
batch count rejection and invalid-suffix rejection preserving snapshot, tick and
disk, plus empty/status input. Fixture roots are acquired with at most 32 exclusive
creation attempts and cleanup owns only its acquired root. No filesystem fixture
or test body was executed. Outcome reservation and actual-count allocation were
reviewed in source without an injected allocator.

Read-only parser review found no required correction. Whole input and raw-line
policies precede token parsing; fixed six-token storage bounds syntax; ASCII and
control handling agree with [OPERATOR_COMMANDS.md](OPERATOR_COMMANDS.md); numeric
grammar checks precede checked i32/u32 conversion. A complete allocation-free first
pass counts valid commands before fallible actual-count reservation, and a second
pass reads the same immutable input. It cannot publish partial commands or touch
the lifecycle. Cross-team runner review also found no required correction.

The runner uses only originally authored contracts and frozen M8 requirements.
No external implementation, game archive, extracted asset or decompiled code was
read. GPL-3.0-only and prior exposure acknowledgments remain applicable. This is
not a Minecraft command language or compatibility claim. Lead owns compilation
and publication; this team ran no compiler, program, tests, install or I/O.
