# M22 host binding and revoked intent review

## Scope and review criteria

Independent read-only review covers fixed bounded host binding custody,
grant/revoke/reconnect ownership tokens, per-intent binding validation before
actor effects, connected frame admission and fourteen fixture bodies. Frozen
production/contracts and all fixture bodies were reviewed without a required
correction. Complete batch bounds/credits/fallible result reservation
must precede mutation; accepted per-intent failures consume intent while preserving
prior success, and cancellation discards pending intent only.

Bindings are explicit trusted-host grants, not authentication or an assertion
that decoded names, UUIDs, connection numbers or caller flags prove identity.
Operation bytes supply no actor, binding or permission. Old tokens/queued intent
must not silently address replacement grants, foreign owners or retired actors.
Caller association with authenticated identity and connection lifecycle remains
external; LoginGate stays fail-closed and provider contracts remain uninvoked.

No compiler, tests, filesystem scenarios, runtime, callback/provider/HTTP, external
research or imported implementation/data is executed by this reviewer.

## Reviewed production and frame boundary

Read-only review covered integration `bindings.rs`, `bound_actor_intents.rs`,
`bound_actor_frame.rs`, module exports and producer queue/frame contracts. No
production correction was found. Fixed binding storage is fallibly reserved before
checked global process-local owner issuance. Grant validates the live actor, rejects
exact duplicate player keys or actor handles, selects a vacant unexhausted slot and
checks generation increment before publishing. Zero capacity is valid. Private
owner/slot/generation tokens reject foreign, revoked and reused association tokens.
Exhausted counters do not wrap and exhausted retired slots cannot be reused.

Resolve validates both registry token and current actor custody. Actor retirement,
reuse or borrowed restore cannot retarget an existing association. lookup reports
active registry association only; it does not validate actor liveness or permissions.
Stale associations continue occupying capacity until explicit revoke/disconnect.
Those operations clear only the association and leave actors untouched. Exact opaque
16-byte HostPlayerKey equality is original host policy, not a Java profile UUID or
authentication result. One registry enforces uniqueness; separate registries are
caller-owned and establish no globally unique identity/permission system.

The queue stores only token, expected revision and structural intent, never a
resolved actor handle. Whole count/step/query-sum/credit/result-reservation preflight
precedes all charges or actor effects. Every accepted command resolves its token
against the caller-selected Bindings and Actors immediately before dispatch.
Revoked/foreign/stale tokens yield binding errors before actor operations. Actor
revision or motion/inventory errors remain typed separately. Both failure classes
consume accepted intent and conservative credits, while prior successes persist.
Each Move reserves its full query cap even if binding resolution fails without a
query. Empty accepted batches advance local step; cancel_all discards pending intent
only, changing no binding, actor, accepted step or earlier external effect.

advance borrows Bindings immutably for a synchronous batch. Host revocation can
occur before the call and will reject old queued tokens; this is not concurrent
mid-batch interruption or a real-time disconnect guarantee. Caller-selected registry,
actor owner, world and collision policy remain external association obligations.
No arbitrary external collision callback is invoked by the fixed-state queue policy.

The connected adapter admits a complete bounded original ID2 frame after exact
thirteen-byte operation parsing, with binding token/revision supplied separately
by the trusted host. Queue push succeeds before a one-frame consumption receipt.
Incomplete/malformed/unknown/full rejection preserves pending intent; coalesced
input acknowledges only its first admitted frame. Admission need not resolve a
current grant and is not an actor-effect or authorization acknowledgement. Results
need host-owned source correlation; no reply/replay/reconnect wire rule is invented.
M20 direct actor-handle dispatch remains an internal trusted interface, not this
revocable connected-player path. Neither interface advances LoginGate.

## Fixture and provenance scope

Read-only contract review includes [M22_BINDINGS.md](M22_BINDINGS.md),
[M22_BOUND_INTENTS.md](M22_BOUND_INTENTS.md) and
[M22_BOUND_FRAME.md](M22_BOUND_FRAME.md). Four registry source bodies cover
zero/full/duplicate grants, revoke/disconnect/reuse, foreign registry and retired/
reused actors, and fresh borrowed restore requiring a new grant. Eight bound-queue
bodies cover revoked admitted tokens, reconnect, foreign registry/restored owner,
generated collision and revision-dependent transfer ordering, operation/query/cap/
arithmetic preflight, retired actor reuse, pending cancellation/full/zero queue,
and unavailable movement followed by a same-revision transfer. Two frame bodies
cover identical literal payloads with separate host token bindings, one-frame
coalesced acknowledgement, revoked pending tokens and partial/unknown/invalid/full
queue preservation. All fourteen bodies were read, never executed by this worker.

Counter/slot exhaustion, allocator faults and queue-step MAX remain guarded and
source-reviewed rather than induced by these fixtures. Host file operations in
prospective scenario bodies provide no executed filesystem evidence. Lead owns
separate compile-only validation. Logical storage/operations/query reservations
do not establish physical heap, CPU, deadline, concurrent revocation or liveness
proof. Scan work and atomic contention are outside those admission credits.

This review consulted only authored project sources and contracts, with no new
schema/source research, imported implementations or game data. Trusted host grants
do not establish real online authentication, permission policy or release lifecycle.
No provider/authentication calls or LoginGate bypass are added. Exact-release
login/configuration/play, lawful registries/worldgen and runtime acceptance remain
finite separate gates. Original keys, frames, collision and item/state policies
remain explicitly separate from Minecraft semantics.
