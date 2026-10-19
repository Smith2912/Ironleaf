# Exact motion in terminal session custody

This original package extends the checked actor/world/correction transactions
with one coherent terminal handback. It does not enable jumping in the active
packet controller. No production physics profile is selected, and a saved motion
snapshot explicitly refuses the current ground-only bootstrap.

GameplaySlice, CandidateBootstrap and BoundedConnection now return the existing
named FractionalSessionParts, retaining editor, actor, inventory cursor and
optional MotionSnapshot. Native terminal conversion uses the complete parts.
Actor-retirement failures still return the complete model owner. Deliberate
world-only extraction remains separate from this session handback.

SessionCustody retains the optional raw snapshot without choosing physics or
inferring grounding from an integer actor anchor. into_parts returns all four
named fields. record preserves exact IEEE coordinate/velocity bits and all five
phase/input flags, associating motion with the same normalized actor and identity
slot/revision 0/0. A record with motion uses the existing ILPR v2 encoding; absent
motion stays v1. Legacy 37-entry and current 42-entry inventory shapes retain
their distinct cursor positions. All existing item, count, world, generation,
association and shape checks remain required; motion never adds starter items.

retained_motion validates the complete record before returning raw custody,
including when the requested slot is absent. restore_motion separately applies
the explicit profile, trusted tick and known geometry. Acceptance by the custody
adapter establishes neither valid physical contact nor authentication. The
current bootstrap refuses motion before projecting a borrowed saved owner, so
failure leaves its complete record available to the SessionStore recovery path.

Runtime and development exits now retain the existing reconciliation marker on
errors that carry session/recovery ownership, matching the Railway policy. The
shared LaunchError helper borrows the original error and cannot replace its
private owner. Ordinary early Runtime errors do not claim uncertain mutations;
post-connection Runtime results still pass through the existing terminal
handback and checkpoint path. The store marker blocks an automatic fresh retry
after a failed handback or checkpoint; no reset, epoch guessing or refill is
introduced. This is recovery custody, not a durability or peer-receipt claim.

Original regressions cover raw signed-zero/phase retention, malformed whole
records, legacy/new inventory layouts, exact world/cursor/all-role roundtrips,
exhaustion, borrowed bootstrap refusal, deadline and temporary-file save failures,
and an actual retained writer marker while the same private error owner survives.
A Unix-only test checkpoints a v2 file, reloads the exact epoch, then verifies
projection refusal leaves both decoded custody and on-disk bytes unchanged with
the marker retained after store drop. Native entrypoints are compiled during
Linux qualification; tests do not listen, authenticate or run Minecraft.

Remaining gates are an active motion packet controller, a qualified explicit
profile, trusted tick/input reconciliation, loading/correction freeze and ACK
sequencing, authenticated saved-motion projection, and real-client acceptance.
Mining tools, hardness, harvest rules, drops and pickups remain unfinished.
This package establishes no vanilla physics or world-generation parity.
