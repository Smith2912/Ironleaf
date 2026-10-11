# M42 compiler-only integration evidence

M41 was separately published at 020743f3ddae89aa46f2d6b07aeca505a0835975,
tree 8b9b931f3a8bc304d10106b5e702fbf3e0e362e0. M42 exports the independently
authored resident-section projection and promotes its six reviewed fixture
bodies to crates/ironleaf-integration/tests/section_projection.rs. World,
simulation, protocol and root reviewed complete production and fixture/helper
source without a remaining correction. Promotion changed only exports and paths,
not production semantics. No worker executed any authored source.

Installed Windows Rust1.97.1/MSVC, offline dev/test profiles, two jobs and
incremental disabled: cargo fmt --all, cargo fmt --all -- --check,
cargo check --workspace --all-targets --offline -j 2,
cargo test --workspace --no-run --offline -j 2 and
cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings passed.
Ten crates contain470 authored fixture bodies:469 Windows-enabled and one
retained Unix-only body. Nineteen new bodies across M41/M42 compile/link only;
no fixture, helper, assertion, geometry/provider/callback, filesystem scenario,
binary, socket, server/client/oracle, authentication/crypto/HTTP or game ran.

Projection requires an explicitly resident original chunk and caller-supplied
opaque nonnegative IDs. Unique source states, explicit destination aliases,
4096-entry map cap, checked signed coordinates,4096 cells and at most16777216
conservative mapping comparisons are original policies. Allocation is fallible
before admission; failed traversal returns no partial output and does not refund
admitted work. Immutable session/map borrows span output custody. Observed step
and editor revision do not establish freshness after custody ends: unload/reload
requires a future resident-incarnation, bounded comparison or historical-snapshot
contract. Limits are logical work allowances, not instruction/elapsed-time,
allocator fault, physical memory or compiler stack guarantees.

An ordinary rebuild produced an unrun325120-byte status executable with SHA256
375355826E1C8E45551442B486A8A9E3E79733D49DF5B2B9C02573701CD1E877.
Status source and policy are unchanged; exact source/manifest/lock inputs are
recorded by this milestone's published tree. No reproducibility or executable
acceptance claim follows. No dependency or license changed in M42.

The projection is not wire palette packing, biome/light/heightmap/entity data,
registry membership or a chunk packet. M41 remains structural candidate parsing;
TEXT/NBT proves no semantic component validity. Actual registry contents/omission,
bootstrap order, configuration finish, secure login and compatible play remain
gated. Disputed dialog/custom-click and insufficient server-link facts stay
unsupported. Auth fails closed; crash recovery is Unsupported and loading
authority blocked. Existing persistent partial receipts remain explicit.

Next protocol work requires a finite cited layout/sequence relay for outbound
sections/chunks and bootstrap, then independent bounded encoding connected to
this projection. This slice creates no phase permission, authenticated player,
send queue or playable server. Parent owns deployment and user owns in-game
acceptance. Main/review branches, old local edits and Railway remain preserved;
no credential, PR opening, merge, release or deployment occurred.
