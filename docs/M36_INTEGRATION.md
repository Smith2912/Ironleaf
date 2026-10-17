# M36 integration and compiler-only evidence

M35 was separately published and verified at
fdb82075ac2dd2ceb74ded4b3f5cdbeafb60b451 with tree
673eff1d3412e7bbcdbddbee71ad49c8e27ba9a1 before M36 promotion.
M36 adds stationary actor-body sweeping and a connected world/actor motion
entry point. World body/actor body catalogs and current binding/actor/world
observations must all validate before the private actor-position commit.
Source capture/inspection is readonly. Failure retains nested proposal custody;
no fallible operation follows position installation. Exact stage precedence,
contact/ties, no clipping and per-stage charge accounting are explicit in
M36_BODY_COLLISION_MOTION.md and M36_ACTOR_SWEEP.md. These are original host
policies; vanilla movement compatibility is not established.

Four-team production and entire eight-body fixture source review found no
required correction. An unused root production import was removed before final
compiler checks; no behavioral correction. Formatting/check, offline all-target
check, cargo test --workspace --no-run and warnings-denied Clippy passed with
Windows MSVC Rust1.97.1, CARGO_INCREMENTAL=0, two jobs. Eight new bodies compiled,
none executed.410 authored source bodies,409 Windows-enabled plus one retained
Unix-only body. Compiler emitted LLVM text gives connected proposal384/failure448
bytes; each compile-time ceiling is1024. Referenced catalogs/owner allocations,
ABI/spills/alignment/callers/physical stack headroom are outside this value bound.
No binary or size probe executed.

World sweep hard limits remain Manhattan64/candidate4096/pairs262144 plus two
resident anchors. Actor sweep independently limits64/physical4096/live256/pairs
16384. All live body mappings precede actor overlaps. Missing mapping/residency,
coordinate/cap/credit errors refuse whole movement; finite logical work bounds
are not a wall-clock, total heap or repeated-call termination guarantee.
Actor slot/physical box index ties follow exact rational entry infima. There is
no combined earliest hit across actor/world domains, moving-pair dynamics,
gravity/stepping, sliding, clipping or partial travel. A change to any actor
invalidates captured aggregate authority conservatively.

M23 source preserved. Current unrun324608-byte status executable SHA256 is
D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586.
Ordinary unrun rebuild/link permitted; no reproducible byte claim. Build inputs:
reviewed workspace source, Cargo.toml blob8cd397a4be490d6567d40e98c4514c1225a51911,
Cargo.lock blob51aa1f36ed2e48d7fb74abe08ec552da8299441e, installed Rust1.97.1/MSVC,
offline dev/test, two jobs, incremental disabled. Runtime-installed tools only.
Retained licence/template/governance blob hashes verified unchanged. Main
6b553ead0b476cd25d76955b0638b362c6035997 and wave04
e699c53d1b466ac1501791ba724ef8d95f5029c5 verified unchanged; old fork's three
dirty paths remain preserved by metadata-only read. No deployment/Railway,
credentials, auth, recovery, installs, dependency changes, PR opening or merges.
Auth failclosed, recovery Unsupported/loading blocked and ordered partial
persistent receipts remain explicit. No tests/helpers/geometry/providers/
callbacks/FS scenarios/binaries/server/client/oracle/gameplay/network executed.
Runtime geometry/Java26.3/Bedrock parity, real auth and durability unverified.

Next coherent source milestone: bounded serial body-collision intent admission
with fresh live observations per request, preallocated result custody and
explicit earlier-success/later-refusal semantics, followed by compile-only
fixtures and independent review. Runtime acceptance remains the user's gate.
