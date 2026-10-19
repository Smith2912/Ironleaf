# Original staged player motion and coherent motion records

This source milestone adds an original fixed-step motion owner on the existing
fractional full-block resolver. It does not enable jumping in Play. The live
ground-only owner, packet routing and native bootstrap remain unchanged.

`PlayerMotionState` owns fractional position, next-step vertical velocity,
grounded phase, held jump edge, current stance/input and a trusted logical tick.
`MotionProfile::new` requires explicit bounded parameters; there is no selected
Minecraft profile. Tests use exact binary-fraction mathematical examples, not
vanilla reference trajectories. The original policy moves before applying
gravity/drag, clips full cubes, settles supported nonascending next-step phases,
and allows a jump only on a grounded rising edge. Holding jump cannot renew an
impulse on landing. Vanilla held-jump compatibility is unqualified.

Only the exact next trusted tick can prepare a step. Repeated, skipped or
regressed tick IDs and excessive horizontal displacement refuse before world
queries. Input changes do not advance time or consume the jump edge. A changed
support phase must be reconciled by a trusted step before an input-only update.
Support inspection and movement share a single bounded query allowance. Unknown
cells, collision/stance errors and exhausted work return no state mutation.
Discarding a prepared change preserves every field, including time and input
consumption. Callers must inspect one stable world revision and revalidate world,
actor and output custody before committing; the pure owner supplies no such
external authority. Client tick-end and client grounding grant no credit.

The existing coherent `ILPR` record now has an optional motion section. Empty
motion remains byte-identical version 1. Version 2 requires at least one entry:
a big-endian u32 count, then 45 bytes per entry (slot 4, actor revision 8,
fractional position 24, vertical velocity 8 and flags 1). Flags retain grounded,
last-tick jump held, crouch, sprint and current jump request. Raw IEEE bits,
including signed zero, roundtrip exactly. Actor position must equal the floor
of the fractional coordinates. Motion slots are unique and ascending and must
match an existing actor revision and its identity association. Finite velocity
is bounded to four cells per step; grounded records require integral Y and zero
velocity. These format checks do not establish physical world support.

The bounded scanner validates every nested shape, count, bit field and
association before allocating decoded state. It rejects zero-entry v2 trailers,
unknown versions, every truncated prefix, trailing bytes and over-budget counts.
The existing world, actor and complete-record byte limits remain in effect.
`motion_checkpoint` adapts the original owner to these exact fields. Restore
validates the whole record before querying geometry, requires an explicit
profile and trusted tick rebase, and returns explicit absence for legacy/subset
records. It grants no authenticated identity or actor revision authority.

Existing `SessionCustody` and generic `PlayableOwner` cannot yet retain motion.
They explicitly refuse nonempty motion instead of silently dropping it and
resaving version 1. The generic loader retains its reconciliation fence on this
refusal. A Unix-only test exercises the actual saved bytes and writer fence;
Windows only executes the pure refusal checks. This package does not claim
active reconnect persistence of jumping or fractional position.

Focused simulated sequences cover ascent/apex/descent/landing, ceilings, support
removal, positive ascent over a ledge, ledge contact as next velocity reaches zero
or changes sign, saved midair continuation, repeated inputs, stale ticks, query
exhaustion, failed publication and malformed records. The host adapter sequence
serializes and restores each phase through landing while retaining inventory,
identity and world bytes. It does not execute a Minecraft client or native save.

Remaining integration: qualify explicit 26.3 motion parameters; connect the
trusted 50ms scheduler and actor/world/output transaction; reconcile asynchronous
client movement; retain velocity through correction acknowledgment; wire native
terminal/bootstrap motion custody; then run final immutable Linux full checks
and actual-client movement/inventory/dig/place/reconnect acceptance. Full cubes
only: stairs, slabs, water and entities remain unsupported. Exact vanilla world
generation remains a separate unfinished goal. No merge, deployment or reference
execution authority is added by this milestone.
