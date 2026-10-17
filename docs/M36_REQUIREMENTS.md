# M36 original world-and-actor body motion requirements

Status: reviewed implemented contract. Active production is actor_sweep.rs and
body_collision_motion.rs in crates/ironleaf-integration/src; eight fixtures are
promoted at crates/ironleaf-integration/tests/body_collision_motion.rs after
separate M35 publication. Workers execute no compiler, helper or runtime.

This original host policy extends M35 readonly whole-segment world refusal with
the moving actor's continuous AABBs against every other live actor's stationary
admitted body. It introduces no moving-pair dynamics, sliding, time stepping,
velocity, packet/auth meaning or vanilla collision data. Bodies remain immutable
corner-relative ticks under existing validated geometry limits.

Inspect each current live actor's mapping, including mover and explicit-empty
cases. Missing policy is never a silently empty body. Exclude the mover from
stationary collision comparisons but retain its mapping and position validation.
Independently bound physical slots by 4096, live actors by 256, Manhattan distance
by 64 and pair allowance by 16384. Preflight endpoint arithmetic and sufficient
independent credits together before charging. Logical slots count once despite
two scans; conservative pairs are other live actors times moving-box count times
actual catalog maximum boxes, including zero. Neither is a CPU or heap quota.

Shared original exact slab math treats Blocks as closed contact and Allows as
strict positive overlap during positive time. Earliest exact time wins, then
stationary slot order and physical moving/stationary box indices. Report the
entry infimum, not a clipped legal endpoint. Missing later mapping takes
precedence over any nearer known collision. All returned refusals are readonly.

Connected capture runs the existing trusted world-body motion proposal followed
by actor sweep, retaining handle, both immutable catalogs and exact actor/world
observations. Apply revalidates captured owners/revisions and current grant/start
before actor sweep; then delegates to M35's fresh authority/world sweep and
private actor position guard. Success therefore consumes three authority queries,
two world sweeps and two actor sweeps including capture. No callback/allocation
or returned error follows position installation. Inventory and world content
remain unchanged. Any error recovers the private connected proposal, preserving
already spent work and explicit retry/discard custody.

A change to any other actor's position/inventory/revision invalidates the captured
aggregate actor revision conservatively and requires fresh capture. Grant
revocation refuses before geometry. Shared credits can require additional explicit
retry allowances with unchanged observations. Process loss, allocator failure,
concurrent external mutation and disk atomicity remain outside source guarantees.

Author eight prospective bodies for actor tunneling/ties, contact and grazing,
missing/empty policy, numerical/cap/work preflight, connected inventory/world
preserving success, other-actor stale observations, revocation and work retry,
plus world refusal before actor work. Original draft staging kept fixture code
outside Cargo until separate M35 publication. No helper, geometry, fixture, filesystem scenario, callback,
provider, compiler, runtime or git is executed by this team.
