# M48 root source and compiler review

Root reviewed complete original output scheduler production and all eight
prospective fixture bodies/helpers. Protocol, world and simulation independently
reviewed the same complete scope. World review found a full-cycle aggregate
exhaustion edge that could repeatedly grant two writable owners sixteen versus
one operations. The corrected full cycle rotates its start even when the final
slot exhausts credit; partial cycles retain their next unvisited slot. The
existing fairness body now specifies alternating sixteen/one grants and both
offsets seventeen. All final source was rereviewed without a remaining correction.

The first all-target check and no-run link passed; Clippy diagnosed
needless_range_loop on event indexing. Root changed only the loop to a preflighted
event-slice iterator limited to admitted visits and enumerated in the same order.
All reviewers reread the complete repaired source and unchanged fixture bodies.
Formatting/check, all-target workspace check, test-source compilation/linking
with `cargo test --workspace --no-run --offline -j2`, and warnings-denied all-target
Clippy then passed using installed Windows Rust 1.97.1/MSVC, offline dev/test
profiles, two jobs and incremental disabled. No fixture, helper, callback,
executable, filesystem scenario, provider, geometry, transport, socket, auth,
crypto, HTTP, server, client, oracle or game executed.

Ten crates contain 525 authored fixture bodies, 524 Windows-enabled and one
Unix-only. Eight new scheduler bodies compiled/linked only. The rebuilt unrun
status artifact is 325120 bytes, SHA256
73875F8125BA05A53FB2FAB85A018B26CE18D8DE8F73321F1A837C0DB9F48CF8.
Its source/policy are unchanged. Ordinary rebuilding changed its bytes; no
reproducibility, acceptance, real transport fairness or total physical-memory
claim follows. No dependencies, licenses, credentials or deployments changed.

This output-only scheduler requires stable caller pairing/order and nonblocking
trusted transport callbacks. It establishes no authenticated connection registry.
Frame completion receipts are currently consumed locally; an explicit bounded
completion handoff is needed before keepalive/teleport eligibility can be tied to
whole-frame acknowledgement. Stale tokens also follow cancellation, so they are
insufficient completion evidence. Auth/configuration/play remain gated.
