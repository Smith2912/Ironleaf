# Controlled player inventory custody

The real Minecraft 26.3 client report on deployed `c4279997` confirmed the
requested shift-click group works and identified unavailable crafting-input and
offhand storage. This isolated followup extends the original transaction model;
it is not deployed merely because c427 was approved.

## Roles and transaction policy

The legacy 36-slot layout remains available. Fresh native player assembly opts
into 41 owned slots: hotbar0..9, remaining ordinary storage9..36, four crafting
inputs36..40, offhand40. They map respectively to menu36..44,9..35,1..4,45.
Result0, armor5..8 and outside/drop targets remain unsupported. Crafting inputs
hold items only: no recipe lookup, result creation or consumption is implemented.
Offhand custody does not imply hand1 placement or use effects. The later
`HAND_SWAP_CONTROLLED_MILESTONE.md` connects the ordinary outside-menu swap.

Pickup/place, split/merge, left/right dragging and number-key hotbar swaps admit
the new owned roles. Menu mode2 button40 swaps the source with the owned offhand
without changing cursor custody. Quick-move from an auxiliary source targets
ordinary storage only: main storage before hotbar, compatible stacks before
empties. Ordinary storage/hotbar routing is unchanged. No action automatically
fills crafting inputs or offhand. These bounded original policies are not a
claim of universal vanilla inventory semantics or component compatibility.

Close stages cursor return first, then crafting inputs in ascending order,
returning only into ordinary storage. A cursor origin in an auxiliary role is
not a return destination. Offhand is retained. Insufficient capacity discards
the complete prepared candidate without changing live slots, cursor, origin or
revision; terminal handback retains all roles for coherent checkpointing.

All admitted changes use the existing server-derived prepare/preview/commit
owner and output-before-commit boundary. Full prediction and replay identities
include every owned role and the shape. Sixteen semantic history entries remain;
their explicit byte ceiling is 10KiB after adding five padded slots. Client
item/count claims never install state. Stale, replayed, malformed or failed-output
requests preserve the existing authority and correction safeguards.

## Persistence compatibility

The existing coherent record codec is reused with a maximum42 slot entries and
the same512-byte actor-record bound. Exactly37 entries mean legacy36 plus cursor
at36; exactly42 mean owned41 plus cursor at41. Other lengths refuse. The decoder
never interprets an old cursor as a crafting input. Native bootstrap privately
copies decoded legacy storage into41 slots and keeps its separately decoded
cursor; the borrowed saved owner survives projection failure. New saves retain
all roles, cursor and identity with one world/actor epoch. Item23-only and total8
policies, loaded count ceilings, durability fences and identity checks remain.

## Verification gates

Model role/conservation tests, host action sequences, codec migration, failed-save
retention and native projection tests exercise this scope. Synthetic and scripted
tests do not establish actual-client acceptance. Final immutable Linux full tests,
format/lint/release checks and independent review must pass before promotion is
proposed. Windows filesystem-durability failures reproduced on the unchanged
parent remain a separate platform limitation; no guard is weakened to pass them.

Merge/deployment and a visible client retest require separate human approval.
The current temporary container save can persist between workers but does not
survive container replacement. This work adds no recipe, armor, offhand item
effect, tool/hardness/drop/pickup or world-generation implementation.
