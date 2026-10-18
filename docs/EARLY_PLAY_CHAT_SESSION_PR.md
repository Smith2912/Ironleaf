## Change

The actual 6204e1f4 diagnostic confirms configuration ACK followed by refusal of
Play packet 10/payload 834 while loading controls are pending. Pinned 26.3 registration
and codec wiring identifies Chat Session Update 0x0a. Add a narrow allocation-free
validator/discard path for its UUID/expiry and bounded key/signature fields.

The notification grants no loading, teleport, chat-session or identity authority.
Key/signature bytes remain opaque: no DER/RSA, signature, expiry or association
verification is claimed. Secure chat stays unsupported. Canonical nonempty arrays,
complete fields/exact EOF and existing 4095-byte payload/4096-byte frame limits are enforced.
Other IDs keep their current policy; post-ready notifications spend the original
16-envelope/native-hook credit before validation. Authentication and limits are
unchanged.

## Validation

890 workspace tests, 36 Railway-feature tests and all 37 focused tests passed offline
and locked. A separate reviewer independently passed 33 driver and 4 codec tests and
reported no blocking issue. The 834-byte critical-fragmentation regression fails
against isolated live base 6204e1f4 with Bootstrap(LoadingPending) and passes here;
it proves no loading progress until subsequent actual fixture controls/teleport
ACK/movement. Malformed/truncated/noncanonical/oversize/empty/trailing/totalcaps
and the 17th post-ready notification refusal are covered. Workspace/all-target
Railway-feature Clippy passed with warnings denied.

Exact identities/results are in EARLY_PLAY_CHAT_SESSION_REVIEW.md and the results
JSON. A fresh client run must still establish subsequent configuration/play/spawn
behavior; the intentional 16-envelope cap remains a separate limitation. No main
update or deployment is included.

## Provenance and license scope

Original parser/fixtures from the confirmed diagnostic and authorized finite
registration/codec field/width/limit facts in the existing pinned official archive.
EARLY_PLAY_CHAT_SESSION.md and PROVENANCE.md disclose narrow static instruction
metadata exposure and unsupported cryptographic semantics. No game/reference
execution, decompiled source, implementation translation, actual client key/signature,
archive/assets/dataset or new dependency entered the product graph. Existing
licenses and notices are preserved.

## Attribution

Prepared with Codex assistance; separately reviewed by /root/independent_review.
Human owns PR creation; parent owns merge/deployment and real-client validation.
