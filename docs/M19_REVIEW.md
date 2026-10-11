# M19 actor ownership review

## Scope and review criteria

Independent read-only review covers the actor owner, its public
contract and lead fixture source. Required properties are bounded admission with
returned rejected ownership, stable process-local owner/slot generation handles,
no stale/foreign actor mutation, checked revision arithmetic, and movement and
inventory failures preserving actor contents. Retirement must return owned actor
contents exactly once; ordinary caller Drop remains outside preservation.

Opaque state/item IDs, integer point-cell movement and original inventory rules
are original policies, not Minecraft entity physics, permissions or release
registry facts. No external research, compiler, test, filesystem scenario,
callback/provider/HTTP or runtime execution is performed by this reviewer.

## Source and fixture findings

Read-only review covered `crates/ironleaf-integration/src/actors.rs`,
[M19_ACTORS.md](M19_ACTORS.md), the existing movement and inventory primitives,
and all six lead bodies in `crates/ironleaf-integration/tests/actors.rs`.
No required production, contract or fixture correction was found. Compile-only
validation is lead-owned; this report establishes source review, not executed
assertions.

Construction validates positive stack-count policy, fallibly reserves and initializes
the full actor slot bound, then issues a checked global process-local owner ID.
Zero actor and inventory-slot capacities are valid. Counter exhaustion fails rather
than wrapping. Every admission checks incoming inventory length and configured
count policy before publishing it, then increments a vacant slot generation with
checked arithmetic. Failed admission returns the complete actor inline without
an error-path allocation. Inventory's private invariants enforce actual counts.

Private handle owner/slot/generation fields and current occupied-slot checks reject
foreign, retired and reused handles before mutation. Retirement returns actor state
once, immediately removes custody and decrements the occupied count. A retired
MAX-generation slot remains unusable; re-admission resets actor revision to zero
under a new generation. Owner IDs and generations are process-local selectors,
not authentication or portable persistence identifiers.

Both mutation paths validate exact expected revision and checked next revision
before invoking movement/collision or inventory transfer. Underlying movement
stages position and transfer validates both resulting slots before changes.
Returned errors preserve position, inventory and revision. Successful blocked or
zero-distance motion deliberately advances revision even when position is unchanged;
successful transfer advances it once. Actor movement uses read-only resident
queries and changes no session step, checkpoint token or world contents. Arbitrary
collision callback effects are outside rollback and work caps.

Six fixture bodies cover rejected inventory/count policy custody, zero/full actor
capacity, foreign/retired/reused handles, conserved revisioned inventory transfers,
unavailable-world and stale-revision motion errors, and original generated terrain
collision followed by transfer/movement with unchanged dirty world checkpoint
token. Allocation failure, owner/slot exhaustion and revision MAX are reviewed in
source rather than forced by fixture source. Filesystem and callback scenarios
inside those authored bodies were not executed.

Slot and per-inventory limits describe logical resident bounds, not a physical heap
quota: caller-created inventories, allocation over-reservation/overhead, atomic
contention and repeated callback work remain outside them. Explicit retirement
recovers inventory, but caller Drop/process loss can still discard custody.
No automatic actor persistence, permission checks, login transition or release
physics/registry evidence follows. Existing finite authentication, configuration,
play and lawful-data/worldgen gates remain unchanged.
