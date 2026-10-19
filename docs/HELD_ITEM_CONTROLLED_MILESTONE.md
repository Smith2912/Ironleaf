# Controlled held-item loop

This original followup corrects the ordinary drop control binding and connects
the already supported block placement transaction to the owned offhand. It
reuses the existing selected-slot, inventory, motion, mining, ground, ledger,
prediction receipt, output, session and v3 source-custody owners.

## Correcting the earlier drop qualification

Frozen efcb947b passed its authored automated checks, but its ordinary drop
binding is wrong: it treats action4 as one and5 as all. Both the retained
M62_GAMEPLAY_FACTS_RELAY.md:33 and the outside-product sealed relay
voluntary-drop-control-facts-70d65961.json explicitly identify4 as drop-all and5
as drop-one. The new tests used the same mistaken assumption as production.
Independent review missed this contradiction. Those historical test/build and
review receipts remain preserved, but they do not qualify the control binding
or establish release eligibility. That candidate was never deployed.

This followup maps ordinary action4 to all and5 to one, both with sequence0.
Fixed literal packet vectors establish the numeric oracle independently of the
production encoder/dispatch. Menu THROW retains its separate button0=one,
button1=all policy. Repeated ordinary zero-sequence keypresses remain distinct
commands; old mining prediction high-water and pending ACK are preserved.

## Offhand block placement

Hand0 selects the server-owned hotbar slot. Hand1 selects the owned offhand only
in the complete controlled tool/resource profile with that role admitted. The
offhand stack must be the supported plain material; a worn tool cannot place a
block. Empty offhand and unsupported held items receive explicit refusals.
The selected hotbar index, its tool identity and wear, unrelated slots and
cursor remain unchanged. Partial and exhausted offhand counts come from the
actual prepared inventory, never a client count or a projected hotbar decrement.

The existing prepare_resource_placement already stages exact source debit,
changed world, motion reconciliation, Conserve ledger and menu revision in one
guard. The host now chooses the correct source and preencodes that guard's full
inventory snapshot before commit. Complete tool/resource main-hand placement
also uses the actual complete candidate snapshot. Generic and hand-only profiles
retain their existing main-hand slot projection and offhand refusal.

All existing face, target, reach, owned chunk/Y, occupied-block, player-body,
world-border, material, revision, action and output bounds remain in force.
Negative/stale/replayed placement sequences do not grant output or effects.
Valid policy refusals retain the established prediction receipt discipline.
Pending movement correction still gates placement. A resource placement while
an older inventory close remains deferred refuses/reconciles without changing
world/items or consuming the close; the normal trusted tick settles that close.

The full block/inventory plan precedes world, source, motion, ledger, menu and
receipt publication. Failed preparation retains mining/drag/history/custody.
Failed socket output after commit keeps the actual source debit and new block
for coherent terminal handback; it does not replenish either hand. Inventory
publication expires older menu bases through the existing wire-state boundary.

## Scope and evidence

This implements the one admitted block placement action from either admitted
hand. General item use, food, shields, attacks, equipment effects, armor,
crafting recipes/results and arbitrary interaction callbacks remain unfinished.
Hand-only/generic profiles do not acquire offhand placement. Stationary drop
motion and the40-owned-tick voluntary pickup policy remain explicit limitations;
no moving throw, merge/despawn or universal physics/parity claim is introduced.

Only retained finite facts are reused, at private26.3 pin
70d6596173e53d4191e0b815ccc6f1af45bda098. No new foreign body read, source/data/
asset import or reference execution is required. The prior drop relay hash is
fbbad57e1a7335cb2ff836cd574dacba9add5e1e6c05d84bb4e41c197ea8f658.
M62 also identifies hand0/main and1/offhand and the existing use-on payload.
Existing notices and prior exposure remain; no legal clean-room guarantee follows.

Original controller, fixed-vector, fragmented/coalesced post-login transport,
failed-output, terminal/v3 and owned Unix filesystem cases are distinct from
an actual Minecraft-client playtest. Final immutable tests, lint, build and
independent review must qualify this followup; earlier efcb passes cannot do so.
The frozen efcb source/evidence, main/live ba5 and the physical temporary save
are preserved. No merge, deployment, save transfer/reset/migration, new reference
attempt, resource change or client acceptance follows from source checks.
Exact vanilla world generation remains a separate unfinished requirement.
