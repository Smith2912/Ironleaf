# Original ground-item custody and composed pickup

The original Stack/ToolWear, Inventory, InventorySession and Actors are reused.
GroundItems owns up to256 ordered item records under explicit item/unit caps.
IDs are positive, monotonic and never reused. Snapshots retain revision, logical
tick, next ID, position, exact stack and pickup availability. Full shape, ID order
and totals are validated before fallible copying; restore neither sorts nor
refills. Empty restored state retains its clock and next ID.

Spawn and take prepare a complete bounded candidate and preview before commit.
Discarding either consumes no ID, count, clock or revision. Spawn is a trusted
custody input, not a harvest grant. Take checks current item revision, exact ID
and captured stack, positive available count and the owner's pickup delay.
Remainders retain the same ID and exact metadata. One explicit trusted tick must
be exactly the next interval; packets and repeated operations grant no time.
No aging, despawn, item physics or native scheduler is supplied.

prepare_ground_pickup composes a private actor credit, menu revision and ground
take behind one guard. It validates captured actor/menu/ground revisions, exact
source stack and ID, controlled chunk/Y bounds and a finite explicit radius<=4.
Distance uses the original integer actor/drop anchors; this is not fractional
player reach or a vanilla pickup radius. The caller must supply trusted owned
policy/actor custody; this module grants no login or allowlist evidence.

Only ordinary storage is used: compatible partial stacks fill before empty slots.
Cursor/origin, crafting inputs and offhand remain unchanged. Partial capacity
removes only the accepted count, leaving the exact remainder on the ground.
Tool wear and count-one rules survive pickup. Actor/change/menu overflow and
stale/invalid requests refuse without publication. The caller can encode/reserve
the full preview before the combined infallible commit; failed output preparation
discards all three candidates. After commit, transport failure must retain all
owners for terminal checkpointing rather than retry the transfer.

Nine core and five composition simulations cover delay, partial/full collection,
merge order, source/actor/menu staleness, output discard, wear, capacities,
canonical malformed snapshots, counter overflow and restore without refill.
They do not establish coherent filesystem save/reconnect, native transport or
Minecraft-client acceptance. Ground state is not yet part of PlayableRecord or
FractionalSessionParts; it must remain outside active gameplay until complete
terminal/persistence custody is connected.

Remaining mining integration includes timed selected-tool capture and harvest
eligibility, atomic block/tool/drop publication and resource-source accounting,
coherent record/terminal propagation, qualified item/entity packets, fractional
interaction geometry, native mode selection and actual-client testing. Existing
eight-block anti-mint checks, authentication and default native behavior remain.
No foreign implementation, numeric game facts or replacement server is used.
