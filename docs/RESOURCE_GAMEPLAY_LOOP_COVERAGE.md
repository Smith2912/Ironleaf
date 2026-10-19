# Controlled resource-loop coverage

The existing original owners now have two joint model scenarios that continue
through motion, timed tool mining, resource transfers and coherent record reload.
They complement the separately tested hand-resource framed/native construction
path. They do not supply missing tool/entity packet codecs or a client playtest.

The first scenario uses an owned worn tool, selected-slot changes and timed
mining refusals/cancellation before a valid harvest. Discarding a prepared harvest
models denied output admission and leaves the owners unchanged. A v3 record is
encoded and decoded while the player is midair with a pending tool-created drop.
The restored owner continues movement, delayed pickup, tool exhaustion,
inventory/offhand/hotbar transactions, placement and another record roundtrip.
These roundtrips use the actual v3 encoder/decoder with a synthetic epoch1;
they establish in-memory save-format continuity, not disk durability.

The second scenario fills ordinary storage, verifies refusal to spill into
auxiliary/cursor roles, admits a partial pickup, then saves and restores the
remaining ground stack and continues. Material, tool, remaining-wear and loss
equations are checked together. Item IDs, capacities and physical/mining timing
parameters are explicit finite test inputs, not vanilla constants.

Mining attempts and action-sequence state belong to a connection and are not in
the coherent record. The old connection attempt is not rebound; the reload
fixture requires a new timed start and refuses finish-without-start. A record
roundtrip does not claim attempt persistence or a persisted cancellation.

SliceHost now exposes the existing resource pickup intent and prepared
transaction, preserving the same actor/menu/ground revision, delay, reach,
storage and resource-accounting checks. Both complete scenarios remain on that
host through reload, pickup and placement. No second item owner or new pickup
algorithm is introduced. Native tool/entity packets and automatic pickup
scheduling are still unfinished; these direct model calls do not imply that
native packets already reach them.

| Area | Evidence and current limit |
| --- | --- |
| Hand-resource native path | Exact425a6fa4 passed Linux1254 tests, both native features, lint/build and independent review. All three native callers accept explicit programmatic policy; binary defaults remain GroundOnly. |
| Tool wear, drops and pickup | Original model owners and joint simulations; numeric target-version item/component/entity wire facts and native client integration remain blocked. |
| Inventory storage | Human confirmed the live503c1667 crafting-input/offhand/close/reconnect test, following earlier click/drag/shift-click tests. Recipes/results, armor and item effects remain unfinished. |
| Output failures | Existing hand-specific framed partial-write tests plus prepared-effect discard in these tool model scenarios; no actual tool packet output-fault claim. |
| Persistence | Actual Unix file/directory save/reopen tests passed on425; these new joint cases exercise the v3 codec and retained model fields. Windows confirmed directory durability remains unsupported. |
| Actual client | No new native/client tool or resource session was executed. Movement, jumping, mining, placement and reconnect still need one complete exact-build client acceptance sequence. |
| Vanilla generation | Zero genuine official saved fixtures and paired generated-chunk comparisons. The authored yard establishes no generation parity. |

The new joint regression must receive its final immutable Linux qualification
when the existing environment reconnects. Its disconnection occurred after the
completed425 checks and does not invalidate those preserved results. No new
environment, merge, deployment or reference execution is implied.
