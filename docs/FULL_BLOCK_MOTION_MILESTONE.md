# Fractional full-block contact resolution

This isolated source package extends the original ground-locomotion module with
a readonly fractional collision resolver. It does not enable jumping in Play.
The deployed and checked inventory candidates remain separate immutable states.

Existing original body_sweep/body_motion/body_collision_motion were inventoried.
They retain their integer-cell anchors, rational whole-segment inspection and
actor/binding/world-owner revalidation contracts. They do not supply fractional
contact resolution, sliding, gravity, grounded phase or velocity. The new API
reuses GroundControls and the existing player-body dimensions; it does not
replace or weaken these original owners or import another server implementation.

`resolve_full_block_motion` clips a proposed fractional translation against
full block cubes, in Y-X-Z order. It stops normal motion at the first obstructing
face while retaining tangential travel. Exact final contact marks the axis as
blocked. A final clearance pass rejects penetration; representational face
overshoot is moved outward by a bounded adjacent-float adjustment, without a
permitted geometric penetration band. Ground contact requires positive overlap
with at least one known footprint support cell. Every support cell is queried;
known support cannot hide another unknown cell.

Inputs are finite, inside an explicit integer-coordinate margin, with no more
than four cells of travel on each axis. Caller work is capped at256 occupancy
queries. Invalid bounds and limits refuse before any world callback. Unknown
cells, blocked initial bodies, query exhaustion or unresolvable rounding return
no partial result. Query callback effects are caller-owned; a stable world view
and revision revalidation are mandatory before any caller publishes movement.
This geometric travel bound grants no speed, jump or clock authority.

Focused tests cover floor/ceiling contact, descent across intervening blocks,
wall sliding, exact endpoint contacts, tangent and away travel from contact,
partial support and leaving an edge, unknown cells after known contacts,
malformed input, every insufficient query budget, and positive/negative and
coordinate-boundary rounding. They are original synthetic geometry fixtures,
not a Minecraft-client or complete physics playtest.

Before live vertical motion can be supported, connect a server-tick velocity and
grounded/airborne owner, impulse eligibility, bounded gravity, actor/world staged
publication, correction ACK velocity custody and terminal/save motion custody.
The current ground-only owner and FractionalSurvival still refuse changed Y.
Client tick-end and reported grounding must never grant time or jump credit.
Slabs, stairs, water, moving entities and vanilla physics parity remain unproved.
This package supplies no generation parity, merge/deploy or reference execution
authority. Final integrated checks and actual-client acceptance remain required.
