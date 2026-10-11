# M49 root review and compiler evidence

Root read complete changed delivery/scheduler production, all eight new receipt
fixture bodies/helpers and eighteen affected existing delivery/chunk/scheduler
bodies/helpers. No correction was found. Receipt admission bounds the initial
admitted FIFO total to at most 1024 caller cells before callbacks, including
zero-credit calls. Exclusive owner borrows preserve that bound. Exactly whole
acknowledgements populate the returned prefix; partial writes and cleanup do
not. Earlier completions survive later faults; caller tails remain untouched.
Opaque owner-instance generations and queued/partial progress do not turn stale
tokens into proof of delivery or authentication.

Installed Windows Rust 1.97.1/MSVC, offline dev/test profiles, two jobs and
incremental disabled: formatting/check, all-target workspace check, fixture
compilation/linking via `cargo test --workspace --no-run --offline -j2`, and
warnings-denied all-target Clippy passed on the first candidate. Ten crates
contain 533 authored fixture bodies: 532 Windows-enabled and one Unix-only.
No fixture, helper, callback, geometry, filesystem scenario, provider, transport,
executable, socket, auth, crypto, HTTP, server, client, oracle or game executed.

The ordinarily rebuilt unrun status artifact is 325120 bytes, SHA256
E59807BAE303FD7C24B45DD6EE60B948F23FF545E966FE841C2716ED117A4131.
Its source and status-only policy are unchanged. No reproducibility or acceptance
claim follows. Future M50 source remains unexported and outside this compiler
scope. Dependencies, licenses, main/review branches, old fork edits and Railway
remain preserved. Authentication and configuration/play activation stay closed.
