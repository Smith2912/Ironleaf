# Ironleaf developer status

Ironleaf's original Rust implementation is a connected, bounded foundation, not
a playable Minecraft server. Java26.3 behavioral compatibility remains the first
goal, followed by shared Bedrock simulation and an original mod API. Milestone
numbers measure delivered slices, not percent completeness or verified parity.

Authored subsystems include bounded byte/frame parsing and profile boundaries;
NBT/modified UTF text and original record codecs; sparse resident chunks,
original terrain generation and staged jobs; inventory, actor ownership, revocable
host bindings and revision guards; world editing/checkpoint/lifecycle contracts;
exact host-selected shapes, block selection, item placement and actor occupancy;
whole-body world/actor sweeps and serial collision/mixed actor-intent queues.
Queues preserve earlier successes, retain failed motion proposals and share
finite batch work budgets. Their integer movement/contact rules are original
host policies, not verified Minecraft physics or inventory behavior.

Java work includes an opt-in handshake/status candidate, stream/connection
ownership and socket-free driver contracts, bounded login field codecs and an
unrun status-only executable. Login stays fail closed: codecs and host-issued
bindings do not authenticate players. Configuration/play transitions, compatible
registries/chunk streaming, full entities/worldgen/lighting and gameplay are not
supported. Bedrock transport and the mod API remain planned. Crash recovery and
loading authority remain blocked; persistent partial acknowledgements are explicit.

Compiler evidence covers ten workspace crates with offline all-target checking,
fixture linking using --no-run and Clippy warnings denied. The final candidate has428 authored
fixture bodies,427 Windows-enabled and one retained Unix-only source body.
Eighteen new bodies in M37/M38 compiled and linked without execution. Exact
compile/link and source review evidence is recorded in M38_INTEGRATION.md. No fixture, helper,
geometry, filesystem scenario, executable, server/client/oracle or network ran.
Compilation and source review establish no runtime acceptance or speed/parity.

Next concrete developer acceptance candidate: the M38 in-process host-bound
move/transfer/move sequence with exact revision successors, plus a late collision
or exhausted shared budget. Pass evidence would be ordered reports, correct
position/inventory/revisions, preserved earlier commits, unchanged world and
refusal custody. Those fixture assertions remain unexecuted under the user's
compile-only restriction. There is no in-game acceptance candidate for this
simulation slice yet; a client join still requires authenticated login,
configuration and compatible play/chunk output. Current code is available for
source review without activating those gates.

The separate Pumpkin baseline, main/review branches, old local edits and Railway
remain preserved. No merge, release, deployment, new credential or dependency.
