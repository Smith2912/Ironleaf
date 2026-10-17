# M36 connected body collision motion

The connected entry point first captures M35's full world-body inspection, then
inspects the full translation against every stationary other resident actor.
Neither stage changes actor/world state. It retains immutable catalog references,
exact process-local mover handle/token/intent, actor aggregate revision and world
owner/step. Missing any live actor mapping fails closed even with an empty mover;
explicit empty stationary bodies are nonblocking. All other actors are stationary
at their current positions; no relative velocity, pushing or collision response.

Apply checks captured owner/revisions before new work, charges one authority
query and verifies current token, handle, actor revision and position before
actor geometry. It repeats the actor sweep, then delegates to M35's fresh
binding/world-body sweep and prepared actor-position commit. Exclusive Actors
custody and immutable session/catalogs span validation and commit. Only the
actor position/prechecked revision/dirty fields change. Inventory/world state
remain intact; no returned error, query, allocation or callback follows commit.
Inline rejection retains the nested proposal for explicit retry/discard.

A successful capture/apply consumes three authority queries total, two world
sweeps and two actor sweeps. Spent allowances are retained on rejection, never
refunded. Insufficient actor-sweep work spends no actor slot/pair credits;
previous authority/world work remains spent. Stale owner/global/world evidence
refuses before additional work and requires fresh capture. Revocation refuses
before actor geometry. Logical credits are finite inspection quotas, not total
CPU, heap, stack or repeated-call deadline guarantees.

Capture precedence is authority/world then actor evidence; apply precedence is
captured guards/current authority/actor evidence then fresh M35 authority/world.
Within each collision domain earliest exact fraction then documented cell/slot
and physical box indices wins. The wrapper has no combined earliest impact over
both domains; any blocking/error refuses the whole path. It commits the requested
endpoint only when both domains are fully validated clear. No partial movement,
sliding, clipping, gravity, stepping, body rotation or Minecraft physics claim.
Original contact rules and integer Manhattan64 translation remain explicit host
policies. Runtime results, Java26.3/Bedrock parity and real auth remain unverified.
