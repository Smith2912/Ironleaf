## Description

Builds a separate, original Rust foundation for Ironleaf on the isolated rewrite
branch. Nine library crates separate bounded wire/NBT parsing, version evidence,
world ownership, simulation, original storage and integration. The old fork stays
on main/review branches and remains the separate Railway baseline.

M9 adds at most two resident chunks with aggregate/per-chunk bounds, ordered edits
across chunk boundaries and independent checkpoint reports. Complete original
internal frames route through the same session. M10 connects bounded integer-cell
point movement to resident block queries: every traversed cell is inspected under
a query budget, solid cells stop their axis, and errors preserve the actor. Opaque
block collision meaning is caller supplied; no Java player physics is implied.

Exact public packet-source attempts and concrete worldgen algorithm/data requirements
are documented. A parent-authorized pinned generated schema reference is recorded
with its bytecode/data derivation and gaps, without full data/code import. Java26.3
profile resolution remains disabled; login/configuration/play/worldgen are absent.
No runnable server, vanilla storage, entity persistence or release support exists.

## Validation

Four-team source review completed. Nine crates and164 Windows-enabled test functions
compile/link with --no-run;165 are authored including one Unix-only source fixture.
Formatting, offline two-job all-target checks and clippy passed with incremental
compilation disabled. No tests, filesystem scenarios, operator commands, servers,
clients, oracle or automated joins ran. No installs/dependency/deployment changes.

M9 is published separately before M10. Main/baseline and existing local changes
remain preserved. This replacement must not be merged as routine fork maintenance
or deployed over the baseline. Human opens PRs and owns runtime acceptance.

Next narrow Java milestone reviews permitted pinned handshake/status field excerpts,
then independently implements only evidenced layouts/transitions under an explicitly
experimental boundary. Packet/error-limit conflicts and runtime acceptance remain
visible; no universal compatibility claim follows from source or compilation.

> This description was drafted by an AI agent (Codex, GPT-6).
