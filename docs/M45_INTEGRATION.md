# M45 typed construction compiler-only evidence

The typed constructor now builds candidate CB2e outer payloads directly from
explicit borrowed heightmaps, sections, entities, masks and update arrays. A
pure helper connects that validated output to bounded uncompressed framing.
No existing encoded outer packet is required. Canonical length/count prefixes,
BE scalars, physical order and duplicates remain explicit. Present entity data
must be an exact bounded unnamed compound; absence emits TAG_End0.

M44's Budget fields remain private. Narrow crate-only new/work/entries/
remaining_work/next_pass methods and compound validation are reused without
replenishing work between writer passes. All count-pass field/NBT validation
and second-pass work admission precede fallible output allocation. There is no
extra decode pass. An explicit compound-only builder window can differ from a
decoder's root-plus-following-payload window, so the same tiny work quota need
not admit both construction and subsequent decode. Payload/frame buffers may
coexist under independent caps; no phase, send, transport or world authority
results.

Four-team entire production/seam/adapter and ten fixture/helper source review
found no remaining correction. The initial compiler caught E0506 in one fixture
that mutated an array while input retained its borrow. Separate immutable
absent/present arrays repaired only that fixture; all reviewers reread the
change. No production behavior or assertion changed. Literal17payload/18body/
19frame,54multifield, root offset15, canonical128prefix offset29, word payload27
and shared work20 versus19 are prospective assertions only.

Final installed Windows Rust1.97.1/MSVC, offline dev/test profiles, two jobs and
incremental disabled: workspace formatting/check, all-target cargo check,
cargo test --workspace --no-run --offline -j2 and warnings-denied all-target
Clippy passed. Ten crates contain500 authored fixture bodies:499 Windows-enabled
and one retained Unix-only body. Ten new bodies compiled/linked only. No fixture,
helper, assertion, geometry/provider/callback, filesystem scenario, executable,
socket, server/client/oracle, auth/crypto/HTTP or gameplay ran. M46 source is
unexported with fixtures outside Cargo and excluded from this compiler claim.

The ordinary rebuilt unrun status executable is325120 bytes, SHA256
8294B74615CC79779DF8BB3FC666F576208A3EE0082FFBF08B7E911F178C34DF.
Status source/policy are unchanged; exact inputs are recorded in this milestone's
published tree, parentc27ee45a2c10041fb4ca514b7ded848e8026ad33. There is no
reproducibility or executable acceptance claim. No dependency/license/install
changed. Finite reference facts/provenance remain in M44_PLAY_FACTS_RELAY;
no new game source, data, registry, archive or asset was imported.

The next substantive source operation is M46 bounded original block-light
computation from explicitly supplied emission/attenuation/boundaries. See
REMAINING_CAPABILITIES.md for the concrete executable-server gaps. This closes
typed outer construction only: sections stay opaque; registries, biome/heightmap/
light rules, previous-mode sentinel, bootstrap and secure login stay gated.
Auth fails closed, recovery is Unsupported and loading authority blocked.
Rewrite is unplayable. Main/reviews/old local edits and Railway remain preserved;
no PR opening, credential, merge, release or deployment occurred.
