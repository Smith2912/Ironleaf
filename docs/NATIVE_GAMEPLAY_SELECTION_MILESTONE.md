# Explicit gameplay selection through ordinary native callers

The guarded runtime, development host and Railway worker now honor one pure
programmatic `GameplayMode` carried by their existing configuration. The choice
constructs either the existing ground-only owner, an explicit motion owner, or
the hand-resource motion owner. No second model is introduced. All nondefault
motion and mining parameters must be supplied by the caller; this change does
not declare a qualified Minecraft26.3 physics or hardness profile.

The three callers select their existing fixed session policies: Diagnostic for
the guarded/development paths and Railway60 for Railway. The mode cannot select
authentication, membership, bind addresses, persistence paths, process/session limits
or deadlines. Ordinary parsers and constructors still select GroundOnly. No new
argument, environment variable or saved packet can enable a mode. Config and
Launch retain PartialEq; their Eq marker was removed because the explicit model
profiles contain floating-point values.

The same constructed bootstrap reaches preauthentication reservation and sealed
service admission. Saved identity and allowlist checks precede reprojection;
output reservations use the projected saved owner. Terminal state still returns
through the coherent save owner. Missing or incompatible saved modes refuse;
there is no new budget, clock or inventory refill on resume.

This package joins existing owners to the actual native call sites. Its unit,
transport and filesystem tests remain simulations or bounded offline tests.
No listener, native authentication or actual client was run for this milestone.
The shipped binaries retain ground-only construction until a separately checked
source configuration explicitly supplies a mode. No merge or deployment is part
of these source edits.

The next gameplay acceptance gate is an authorized exact-build client session:
loading, movement and correction acknowledgments, crouch/sprint, timed hand
digging start/cancel/finish, selected-slot placement, inventory and reconnect.
Hand-only stone destruction yields no stone item. Tool-assisted drops, ground
entity packets, item effects and vanilla generation remain separate unfinished
work. A synthetic yard and explicit motion policy prove none of those claims.
