# M44 compiler-only candidate play integration

Pure payload/frame codecs implement the finite factual relay's CBkeepalive2d,
SBkeepalive1c, CBposition49, SBacceptance00 and CBchunk-with-light2e outer
envelope. Scalars preserve signed IDs and all float bits without correction
semantics. Chunk sections and four masks remain opaque bytes; entity NBT uses
TAG_End0 absence or structural unnamed compound10. Heightmap words and individual
light arrays are bounded without inventing registry or spatial interpretation.

Private borrowed chunk views admit no raw construction or caller mutation. The
encoder rechecks the current payload cap before reparse, then revalidates all
fields under current budgets. Count/fill passes share one total work account;
insufficient second-pass allowance refuses before allocation. Encoded chunk
representation, including accepted noncanonical VarInts, is preserved. Scalar
constructors emit canonical VarInts. Framing stages the payload before bounded
frame allocation; both independently bounded buffers can coexist. No stream,
phase, owner, binding, world or authentication state mutates.

Four-team complete source review covers production, helper contracts, ten
payload fixture bodies and three frame bodies. An early current-payload
parse-ahead was corrected before compilation; a stale argument-order concern
was retracted after checking the existing MUTF signature. Root promoted the
exact reviewed draft fixture source to crates/ironleaf-java/tests/play.rs.
Literal assertions cover signed/raw bits, borrowed field offsets, NBT0/10,
light2048/2049, exact10decode/20encode shared work and frame body66/38.
No assertion has executed.

Initial checking/linking passed; Clippy required a scoped large-enum allowance
for the deliberately allocation-free borrowed Copy envelope. The installed
target diagnosed304-byte chunk data and312-byte enum; static per-target ceilings
now enforce enum<=320 and frame<=328. All reviewers approved the representation
repair. These are inline custody limits, not total stack or physical memory
guarantees. No boxing/allocation failure or behavior was added.

Final installed Windows Rust1.97.1/MSVC checks, offline dev/test profiles, two
jobs and incremental disabled: workspace formatting/check, all-target cargo
check, cargo test --workspace --no-run --offline -j2 and warnings-denied
all-target Clippy passed after the repair. Ten crates contain490 authored
fixture bodies:489 Windows-enabled plus one retained Unix-only body. Thirteen
new M44 bodies compile/link only. No fixture/helper/probe/geometry/provider/
callback/filesystem scenario/executable/socket/localhost/authentication/crypto/
HTTP/server/client/oracle/gameplay ran. No dependency/license/download/install
changed. The ordinary rebuilt unrun status executable is325120 bytes, SHA256
9E4BFECB1E5D22386D7DF2F8CC26EC05AAF9364168827B6EC6ACDF31AEC56D21.
Source/policy remain unchanged; exact inputs are in this published tree, parent
M43commitb6c518784d453443c5110b036b9286f79c7b8029. No reproducibility or runtime
acceptance follows from the artifact hash or compilation.

The next coherent unblocked step is a typed bounded outer-envelope constructor
using explicit supplied heightmaps/entities/masks/light/opaque sections; current
chunk encoding requires an existing validated outer payload. A future world
connection also needs explicit release registry/dimension association and a
send-custody contract. M43's original palette never substitutes for Minecraft
wire sections. Manual section evidence lacks spatial/order/count semantics and
independent corroboration. Actual registries, heightmap/light meaning, bootstrap
order/omission, previous-mode sentinel, secure login and configuration/play
activation remain gated. Current game mode VarInt is separately corroborated
by authored prose, without resolving previous mode or join-game as a whole.

Auth fails closed. Recovery stays Unsupported and loading authority blocked;
existing partial persistent receipts remain explicit. Rewrite remains unplayable.
Main/review branches, old local edits and Railway are preserved. No PR opening,
credential, main merge, public release or deployment occurred.
