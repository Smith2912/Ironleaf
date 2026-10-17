# M89 replacement orchestration source handoff

Base integration commit `ad980e985bd2ed0ece4c1af1da419c4774ad61d6`
combines the reviewed M77 replacement-driver handover with local M88. The sole
merge overlap preserves M88's exact Login Acknowledged prefix parsing and retained
Configuration tail transfer, then refreshes the handover's cumulative usage
witness before constructing the bounded host connection.

`fixture/src/production_replacement_drivers.rs` now contains the remaining closed
fixture orchestration. It installs the already prepared `SessionPlan` in
`PendingSocketLogin::new_with_plan` before Hello or KEY work, retains the same
`ConnectionAdmissionOwner` through production `session_pipeline::run_bounded`,
and drives the four replacement cases with finite poll counts and the plan's
immutable deadlines:

- full session requires completed Configuration, Play readiness and an accepted
  production keepalive before output quiescence and the final disconnect;
- early Configuration input requires the exact terminal `EarlyInput` refusal
  before Play;
- pending output requires actual retained bytes and a post-Login increase in the
  transport's pending-write counter, then signals the external controller before
  requiring an exact terminal transport fault;
- encrypted continuation requires completed Configuration, Play readiness, two
  actual actions, a production model tick, drained output, strict bidirectional
  cipher-usage advance and the unchanged session nonce.

Every completed sequence consumes the exact returned editor through the production
terminal checkpoint using the same whole-session deadline. Terminal checkpoint
failure remains owned in a boxed `TerminalBlocked`; it is not converted into a
durability claim. The pending-output callback is coordination only and supplies no
socket count, identity, cipher, checkpoint or admission authority.

Validation used Rust/Cargo 1.99, at most two jobs, incremental compilation disabled,
locked offline dependencies and the existing explicit OpenSSL 3.5.9 prefix. The
preserved M77 receiver package was materialized only as an untracked compile overlay:

- workspace formatting and all-target checking passed;
- host all-target Clippy with warnings denied passed;
- native-http playtest-host all-target Clippy with warnings denied passed;
- the receiver overlay all-target Clippy with warnings denied passed;
- its test executable compiled and linked with `--no-run`.

An independent static reviewer inspected the final source diff against `ad980e9`
without editing or executing it and approved it with no concrete defects. The
review specifically confirmed plan-before-Hello binding, same-owner lifetime,
the four case predicates, pending-output coordination, terminal custody, retained
M88 ACK-tail behavior, cumulative usage/nonce evidence and finite bounds.

No test body, fixture, server, socket, native/auth flow, container, listener,
checkpoint, deployment or Railway operation ran. This source and link evidence does
not qualify peer interaction, kernel backpressure, authentication, native ciphers,
filesystem durability, worker cleanup, host containment or client compatibility.
