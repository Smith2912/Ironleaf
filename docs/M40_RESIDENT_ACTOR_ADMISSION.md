# M40 resident actor admission contract

Concrete gap: actor custody previously admitted trusted host state independently
of world residency and body mapping. This original host operation connects these
owners before a future player creation path. It creates no authentication, host
binding, network entity ID, registry mapping or protocol transition.

The wrapper owns incoming actor/inventory custody on every recoverable refusal.
It performs a full zero-motion world body sweep, including anchor residency and
all required shape mappings, then an incoming-body check against every live
actor. Missing later body mappings take precedence over earlier known overlap.
These scans consume caller credits with existing finite policies; already charged
work is never refunded. World-domain refusal precedes actor-domain inspection;
there is no combined earliest-contact ordering across domains.

Prepared actor admission prechecks a vacant slot, inventory limits, generation,
count and global revision. Its private predicted handle permits a fallible staged
body catalog append before actor effects. Catalog refusal explicitly cancels the
guard and returns the incoming actor. Successful commit assigns the prechecked
actor state and prebuilt catalog under exclusive borrows, with no callback,
lookup, recoverable allocation or fallible operation after the first live write.
Dropping an uncommitted guard leaves live actors unchanged but discards its owned
incoming inventory; callers seeking custody must explicitly cancel it.

Catalog staging retains configured entry/box limits and privately validated
geometry. It boundedly copies existing mappings plus the predicted handle; stale
retired mappings remain subject to the entry cap and are not silently removed.
Empty bodies are an explicit host policy, never implicit missing geometry. The
operator must manage catalog retirement/lifecycle in a later coherent slice.
Allocator abort, process death and durable cross-owner transactions are unproved.

Requirements: readonly geometry performs no loads, allocation, callbacks or live
mutation; every failure preserves actor count/generation/revisions and incoming
inventory; success has one actor revision0 and one global revision increment,
matching handle-to-body policy, unchanged world step. Exact contact and integer
coordinates are original policies, not established Minecraft player dimensions,
physics or spawn rules. Zero-motion geometry assertions and filesystem fixture
bodies remain source-only under the user's compile/link restriction.

This is progress toward a playable path, not an in-game acceptance substitute.
Next blockers remain secure authenticated login, configuration/bootstrap evidence,
registry-aware compatible play entity/chunk output, and user-run gameplay checks.
Recovery remains Unsupported, loading authority remains blocked, and partial
persistent acknowledgements remain explicit. No runtime or deployment is enabled.
