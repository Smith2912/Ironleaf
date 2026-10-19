# Predicted actions, safe controls and correction custody

Base: `b620bec221b62d2373c144732026fa3bc603aa6c`.
The attached real-client trace (Library Pasted text(1).md) reaches loaded/ready/Play,
then refuses packet41 (`0x29`)/payload11 with generic play-input-refused. Earlier
position corrections temporarily clear ready, and matching packet0 ACKs restore
it. Neither the action/sequence nor movement coordinates are present, so the old
log cannot prove the exact terminal semantic error or movement restriction.

## Confirmed integrated defects and repair

Pinned26.3 finite constructor/callsite metadata proves that normal PlayerAction
controls1(direction),2(abort),4/5(drop),6(release),7(swap) and8(stab) use the
three-argument constructor, which supplies literal sequence0. Predicted START0
and STOP3 use explicit-sequence construction. The previous integrated fixture
assigned increasing sequences to controls and missed this distinction.

The original bounded regression accepts START/sequence1, then deterministically
fails on ABORT/sequence0 with StaleSequence. A related regression proves that the
same safe ABORT is rejected as LoadingPending while a movement correction awaits
its actual ACK. This candidate treats these as one correction/dig/control flow.

PreparedControl owns only the existing attempt. It cannot change the strict
prediction high-water mark or pending ACK. Zero direction requires the same target
and actor/world revisions; matching zero abort may cancel even stale custody,
because cancellation grants no world effect. Wrong-target/absent controls receive
bounded refusal without retargeting. Zero drop/release/swap/stab still refuse item
behavior and preencode authoritative inventory correction; they create no receipt.
Strict prediction ordering for START/STOP/place/use is preserved, including stale
or zero replay refusal after a positive watermark.

After Play has actually begun, with actual loaded+batch prerequisites, only fully
parsed zero controls1/2/4..8
can run while a correction is pending. They neither clear the teleport nor grant
readiness, new movement or a mutation. Wrong ACKs and predicted start/finish/place/
use still refuse. Output drain and existing envelope/rate/native/IO/poll/deadline
charges remain in force. Before the initial position ACK/Play transition the prior strict boundary remains;
new inventory correction output never borrows Bootstrap phase reservations.

## Diagnostics and limits

Fatal sequence, malformed gameplay/inventory and pending-position refusals now
have closed static categories. `last_movement_refusal` records a fixed label for
the most recent refused movement: ground-height, step-limit, collision, chunk-
boundary, nonfinite, action-limit or model-refused. It is a sticky historical
witness retained after later success, not proof that the last frame or terminal
failure had that cause. No payload, coordinate, identity or raw nested exception
is logged. Ground-only and per-step restrictions remain intentional; this patch
adds no jumping, physical crouch/sprint or relaxed collision authority.

## Evidence and exposure

Primary client packet-constructor metadata is outside the product graph:
`/workspace/IRONLEAF_ACTION_SEQUENCE_CLIENT_METADATA.json`, SHA256
`39ab7d9fa96d2b486fa2b7fccc9ab5b4d530f1b72f896dc19cbc0c9dd833417f`.
Independent audit: `/workspace/IRONLEAF_ACTION_CUSTODY_REVIEW_METADATA.json`, SHA256
`371d1e462a5dd2728f6a6febe28b893080d343b4b96153fd65599d7f0b78a3da`.
The existing server62294556-byte and client41483720-byte archives were rehashed
against their documented d052f14d…9be64 /4508d006…c9a2d SHA256 pins. Inspection
used only finite named packet constructor/enum/prediction references and scalar
format facts. No game/reference classes ran, no decompiled implementation was
translated, and no reference archive, implementation, registry data or asset was
imported into the build. Fixtures are original synthetic input.

Custody-flow tests cover both failures, coalesced control/ACK across all
frame splits, malformed/replayed input, cancellation, strict initial/pending gates,
movement correction, subsequent valid digging, inventory reconciliation and cleanup.
The existing complete flow and production-assembly tests retain placement and
output/conservation checks. Exact final counts/log identities are in
ACTION_CUSTODY_RESULTS.json; independent closure is ACTION_CUSTODY_REVIEW.md.

The separate selected-logo work is not falsely marked complete: see
LIVING_IRON_FAVICON.md. No actual source image bytes were available to bind into
the status response. CONTROLLED_CHUNK_GOALS.md distinguishes completed scoped
integration from real inventory, branding and generation gates. No deployment is
recommended solely from a repaired packet; actual-client qualification and all
unfinished milestone decisions remain explicit.

## Final validation

950 workspace tests and40 Railway-feature tests pass;0 failures. The existing
explicit60-second wall-clock fixture remains ignored. All-target workspace
Railway-feature Clippy passes with warnings denied. Three actual staged Docker
integrity checks pass, including tamper refusal. Independent review reran26
selected Rust tests. No Cargo.lock, dependencies, runtime limits or authentication
changes were introduced. Source/mock success is not actual-client verification.
