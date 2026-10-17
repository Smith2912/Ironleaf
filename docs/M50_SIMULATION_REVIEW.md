# M50 simulation source review

Reviewed the entire original `crates/ironleaf-java/src/correlation.rs`, the
permanent claim addition in `delivery.rs`, and all twelve prospective bodies
and complete helpers authored at `task/m50-draft/correlation.rs` and promoted
unchanged apart from formatting to `crates/ironleaf-java/tests/correlation.rs`.
Reread the final formatted production and all twelve promoted bodies/helpers.
Also reread all eighteen affected existing bodies and complete helpers in
`tests/delivery_tests.rs` (eight), `delivery_chunk_tests.rs` (two) and
`delivery_receipts.rs` (eight). The claim adds no frame, acknowledgement,
progress or receipt behavioral change. No remaining required
source correction was found. A fixture expression that borrowed its delivery
owner immutably while acknowledging it mutably was corrected by staging the
receipt before the completion call. No compiler, helper, fixture, callback,
socket, provider or executable was run by this worker.

The generation claim is private to delivery and cannot be released by dropping
the correlator. Construction performs no fallible work after claiming it.
Closed-owner refusal precedes duplicate claim. Two fixed records, bounded
progress scans, signed strict highwater and accepted-operation clock updates
retain finite history and distinguish generation lifetime from remote identity.
No request, duplicate construction, lexical-drop claim burning and a fresh
generation are explicitly represented in the source fixtures.

Literal keepalive framing, raw teleport bit preservation and two independent
kinds are covered without applying response coordinates. Partial progress and
stale rows do not imply completion. Receipt tests require exact generation,
token, original byte count and retained capacity alongside removal from the
same open owner. Queued and partial receipts, unrelated or foreign tokens,
metadata changes and duplicate reports preserve prior correlation state.
Whole caller-reported acknowledgement remains distinct from peer processing.

The complete scripts cover occupied kinds, cancelled bytes remaining queued,
strict signed limits, deadline overflow and equality, regressed caller ticks,
frame/capacity admission failures, atomic two-record synchronization, foreign
close refusal and active-status closure. The connected scheduler scripts carry
partial then whole results into completion and acceptance; another script
preserves a whole receipt followed by a transport fault but rejects it after
owner closure. A cancelled frame can still be written without regaining echo
eligibility. Earlier external acknowledgements are not reversible.

Read `AUTH_ADAPTER_FEASIBILITY.md` as a conditional design assessment. No
required scope correction was found: it distinguishes public library APIs and
limited local metadata from approved native inputs, provider selection,
side-channel behavior, release-specific endpoint/session evidence and runtime
validation. Its added native DER/modulus preparse caps and explicit native
operation cost caveat preserve that distinction. It approves no installation,
dependency change, credential access
or authentication transition. This milestone adds none of those capabilities.

Root, protocol and world whole-source and twelve-body reviews report no
remaining correction. Parent-owned promotion and the first formatting,
offline all-target checking, `--no-run` linkage, Clippy with warnings denied
and final format-check pipeline passed. The parent reports 545 authored bodies,
544 Windows-enabled and one retained Unix-only body. No body was executed.
The ordinarily rebuilt, unrun status artifact is 325,120 bytes with SHA256
`DBAFFE79EA627E29457C85758F54C1C2E914B829F0AEF73492A1C63C549DE0FE`;
that compiler artifact establishes no runtime acceptance or reproducibility.
The source assertions are prospective evidence only;
no Java26.3 runtime parity, active connection/bootstrap or authenticated gameplay
claim follows from them.
