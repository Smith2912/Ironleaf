# Controlled-chunk protocol coverage

This is a dispatch and scope inventory for the pinned Java26.3 / protocol777 client, not a claim that every registered packet is emitted in a normal join. The real trace proves loading completed and then packet42 with a three-byte body reached the unsupported dispatch. Pinned registration and field facts identify it as Player Command, not another version’s entity-action table.

The integrated milestone reuses authenticated login, ConfigurationExchange, bootstrap prerequisites, finite movement/look, eight starter-item inventory, dig/place validation and keepalive. New advisory parsing validates syntax without granting movement, inventory, authentication or readiness authority. Stateful interactions require model effects and honest server responses; none may be admitted by blanket discard. Unknown IDs and unlisted action subtypes continue to refuse.

Evidence is finite archive metadata inspected outside the product graph. No game/class execution, implementation translation, extracted registry dataset, or game assets enter the build. Each row below comes from pinned GameProtocols registration order. Names are wire facts, policies and implementations are original. Local canonical VarInt and Boolean rules are intentionally stricter than permissive primitive readers.

## Play: all69 registered serverbound IDs

Status describes the integrated candidate on `feat/controlled-chunk-flow-20261018`, based on deployed `17db1db409203ecc49968a55bad183eeacaa0d11`. Scope refusals are intentional explicit gaps, not notifications to ignore. Runtime test evidence and review are recorded separately by the integration owner; actual-client acceptance remains pending.

| ID decimal (hex) | Packet | Handling boundary |
| --- | --- | --- |
| 0 (0x00) | ACCEPT_TELEPORTATION | **Stateful existing**. Match server-issued teleport before readiness. |
| 1 (0x01) | ATTACK | **Explicitly unsupported**. Entity combat/damage absent. |
| 2 (0x02) | BLOCK_ENTITY_TAG_QUERY | **Explicitly unsupported**. Debug block-tag queries not advertised. |
| 3 (0x03) | BUNDLE_ITEM_SELECTED | **Explicitly unsupported**. Bundle UI/items absent. |
| 4 (0x04) | CHANGE_DIFFICULTY | **Explicitly unsupported**. Operator difficulty changes forbidden. |
| 5 (0x05) | CHANGE_GAME_MODE | **Explicitly unsupported**. Game mode authority forbidden. |
| 6 (0x06) | CHAT_ACK | **Explicitly unsupported**. Secure chat acknowledgment has no active chat stream. |
| 7 (0x07) | CHAT_COMMAND | **Explicitly unsupported**. Commands not implemented. |
| 8 (0x08) | CHAT_COMMAND_SIGNED | **Explicitly unsupported**. Signed commands not implemented. |
| 9 (0x09) | CHAT | **Explicitly unsupported**. Chat not implemented. |
| 10 (0x0a) | CHAT_SESSION_UPDATE | **Validated advisory existing**. Bounded session-key notification; secure chat unavailable. |
| 11 (0x0b) | CHUNK_BATCH_RECEIVED | **Stateful existing**. Batch response tied to sent bootstrap; no premature readiness. |
| 12 (0x0c) | CLIENT_COMMAND | **Explicitly unsupported**. Death/respawn and statistics request need real stateful behavior. |
| 13 (0x0d) | CLIENT_TICK_END | **Validated advisory existing**. Empty tick end; grants no model tick credit. |
| 14 (0x0e) | CLIENT_INFORMATION | **Validated advisory existing**. Bounded preferences; fixed view/model policy. |
| 15 (0x0f) | COMMAND_SUGGESTION | **Explicitly unsupported**. Command suggestions not advertised. |
| 16 (0x10) | CONFIGURATION_ACKNOWLEDGED | **Explicitly unsupported**. Server never requests Play reconfiguration. |
| 17 (0x11) | CONTAINER_BUTTON_CLICK | **Explicitly unsupported**. No non-player container is opened. |
| 18 (0x12) | CONTAINER_CLICK | **Bounded authoritative refusal/resync**. Validate hashed-stack wire predictions and default inventory transaction; return server-owned46-slot snapshot and empty cursor. No click, transfer, crafting or stack mutation is granted. |
| 19 (0x13) | CONTAINER_CLOSE | **New bounded advisory**. Only default menu0 close; no transaction or item mutation. |
| 20 (0x14) | CONTAINER_SLOT_STATE_CHANGED | **Explicitly unsupported**. Container slot-state semantics not advertised. |
| 21 (0x15) | COOKIE_RESPONSE | **Explicitly unsupported**. No cookie request is issued. |
| 22 (0x16) | CUSTOM_PAYLOAD | **Validated advisory existing**. Bounded permitted extension channels; no gameplay meaning. |
| 23 (0x17) | DEBUG_SUBSCRIPTION_REQUEST | **Explicitly unsupported**. Debug subscriptions unavailable. |
| 24 (0x18) | EDIT_BOOK | **Explicitly unsupported**. Books absent. |
| 25 (0x19) | ENTITY_TAG_QUERY | **Explicitly unsupported**. Entity debug queries unavailable. |
| 26 (0x1a) | INTERACT | **Explicitly unsupported**. No interactive entities exist. |
| 27 (0x1b) | JIGSAW_GENERATE | **Explicitly unsupported**. Worldgen/operator interface unavailable. |
| 28 (0x1c) | KEEP_ALIVE | **Stateful existing**. Exact outstanding keepalive, existing deadlines and no early reply. |
| 29 (0x1d) | LOCK_DIFFICULTY | **Explicitly unsupported**. Difficulty lock authority forbidden. |
| 30 (0x1e) | MOVE_PLAYER_POS | **Stateful existing**. Ground-only checked movement in owned chunk. |
| 31 (0x1f) | MOVE_PLAYER_POS_ROT | **Stateful existing**. Same movement plus finite checked look. |
| 32 (0x20) | MOVE_PLAYER_ROT | **Stateful existing**. Finite look; does not grant displacement. |
| 33 (0x21) | MOVE_PLAYER_STATUS_ONLY | **Stateful existing**. Checked status-only movement. |
| 34 (0x22) | MOVE_VEHICLE | **Explicitly unsupported**. Vehicles absent. |
| 35 (0x23) | PADDLE_BOAT | **Explicitly unsupported**. Boats absent. |
| 36 (0x24) | PICK_ITEM_FROM_BLOCK | **Explicitly unsupported**. Pick-block requires scoped inventory authority, not creative insertion. |
| 37 (0x25) | PICK_ITEM_FROM_ENTITY | **Explicitly unsupported**. No target entities/pick authority. |
| 38 (0x26) | PING_REQUEST | **Explicitly unsupported**. No latency-ping request feature advertised. |
| 39 (0x27) | PLACE_RECIPE | **Explicitly unsupported**. No recipe display/recipe inventory offered. |
| 40 (0x28) | PLAYER_ABILITIES | **New bounded advisory**. Only no-flying flags0; flying remains refused. |
| 41 (0x29) | PLAYER_ACTION | **Stateful existing/integrated**. Existing dig sequence and custody authority; direction-change1 requires same custodied target and revisions, emits receipt without mutation. Drop4/5, release6, swap7 and stab8 validate and produce receipt plus authoritative inventory resync; no drop entities, food/tool effects or item mutation. |
| 42 (0x2a) | PLAYER_COMMAND | **New bounded advisory**. Self entity, sprint start1/stop2, data0; no speed credit. |
| 43 (0x2b) | PLAYER_INPUT | **Validated advisory existing**. Seven key flags including crouch; no jump or displacement authority. |
| 44 (0x2c) | PLAYER_LOADED | **Stateful existing**. Exact empty loaded notification; prerequisite only, no readiness shortcut. |
| 45 (0x2d) | PONG | **Explicitly unsupported**. No ping challenge is issued. |
| 46 (0x2e) | PUNCH | **New bounded advisory**. Exact empty punch; no entity attack or damage. |
| 47 (0x2f) | RECIPE_BOOK_CHANGE_SETTINGS | **New bounded advisory**. Recipe UI open/filter settings; no recipe availability or craft. |
| 48 (0x30) | RECIPE_BOOK_SEEN_RECIPE | **Explicitly unsupported**. No recipe display IDs are offered; refuse unsolicited seen-recipe. |
| 49 (0x31) | RENAME_ITEM | **Explicitly unsupported**. No anvil or rename UI exists. |
| 50 (0x32) | RESOURCE_PACK | **Explicitly unsupported**. No resource pack is requested. |
| 51 (0x33) | SEEN_ADVANCEMENTS | **Explicitly unsupported**. No advancement tree offered; not blanket accepted. |
| 52 (0x34) | SELECT_TRADE | **Explicitly unsupported**. No merchant UI. |
| 53 (0x35) | SET_BEACON | **Explicitly unsupported**. No beacon UI. |
| 54 (0x36) | SET_CARRIED_ITEM | **Stateful existing**. Checked hotbar selection, server inventory authority. |
| 55 (0x37) | SET_COMMAND_BLOCK | **Explicitly unsupported**. Command blocks unavailable. |
| 56 (0x38) | SET_COMMAND_MINECART | **Explicitly unsupported**. Command minecarts unavailable. |
| 57 (0x39) | SET_CREATIVE_MODE_SLOT | **Explicitly unsupported**. Creative stack creation forbidden. |
| 58 (0x3a) | SET_GAME_RULE | **Explicitly unsupported**. Game-rule mutation forbidden. |
| 59 (0x3b) | SET_JIGSAW_BLOCK | **Explicitly unsupported**. Jigsaw editing unavailable. |
| 60 (0x3c) | SET_STRUCTURE_BLOCK | **Explicitly unsupported**. Structure editing unavailable. |
| 61 (0x3d) | SET_TEST_BLOCK | **Explicitly unsupported**. Test blocks unavailable. |
| 62 (0x3e) | SIGN_UPDATE | **Explicitly unsupported**. Signs unavailable. |
| 63 (0x3f) | SPECTATOR_ACTION | **Explicitly unsupported**. Spectator powers forbidden. |
| 64 (0x40) | TELEPORT_TO_ENTITY | **Explicitly unsupported**. Entity teleport powers forbidden. |
| 65 (0x41) | TEST_INSTANCE_BLOCK_ACTION | **Explicitly unsupported**. Test instance editing unavailable. |
| 66 (0x42) | USE_ITEM_ON | **Stateful existing**. Checked hit face/reach/sequence, owned chunk, eight starter items. |
| 67 (0x43) | USE_ITEM | **Bounded authoritative refusal/resync**. Exact pinned hand/sequence/finite-angle syntax; sequence receipt plus server inventory snapshot. No air-use item effect, consumption or movement authority. |
| 68 (0x44) | CUSTOM_CLICK_ACTION | **Explicitly unsupported**. No custom-click dialog is offered. |

## Configuration: all10 registered serverbound IDs

The main flow metadata has an empty Configuration registration list. The separate finite AUX metadata records serverbound registration references in order; these supply the following table. ConfigurationExchange accepts only packets justified by its current offer/phase, even when a general-purpose codec exists.

| ID | Packet | Handling boundary |
| --- | --- | --- |
| 0 | CLIENT_INFORMATION | Existing bounded preferences; no registry or phase authority. |
| 1 | COOKIE_RESPONSE | General codec exists; exchange refuses because no cookie request is issued. |
| 2 | CUSTOM_PAYLOAD | Existing bounded, permitted extension handling; no phase progress. |
| 3 | FINISH_CONFIGURATION | Stateful exact acknowledgment only after the matching finish is sent. |
| 4 | KEEP_ALIVE | General codec exists; no Configuration keepalive is issued in finite exchange, so unsolicited response refuses. |
| 5 | PONG | No Configuration ping is issued; unsolicited response refuses. |
| 6 | RESOURCE_PACK | No resource pack is requested; unsolicited result refuses. |
| 7 | SELECT_KNOWN_PACKS | Stateful exact selected-pack tuple versus current offer. |
| 8 | CUSTOM_CLICK_ACTION | No dialog/click action offered; no generic discard codec/admission. |
| 9 | ACCEPT_CODE_OF_CONDUCT | General empty codec exists; no conduct challenge is issued, so exchange refuses. |

## Advisory wire and authority contract

Player Command42 has exactly three canonical signed VarInts: entity, enum action and data. Only entity equal to the owner’s server-issued nonnegative entity, action1/start sprint or2/stop sprint, and data0 are accepted. STOP_SLEEPING0, riding jump3/4, OPEN_INVENTORY5 (the riding inventory command, not permission to open arbitrary menus), and START_FALL_FLYING6 need unsupported gameplay and refuse. Sprint and crouch key flags remain advisory; movement remains subject to unchanged ground-only, per-step, chunk and collision constraints.

Punch46 is an exact zero-byte notification with no entity target. ContainerClose19 accepts only canonical default menu0; it cannot open a menu, transfer stacks or reset transaction state. Abilities40 accepts only one byte0; bit1 flying is outside scope and reserved bits malformed. RecipeBookSettings47 is one canonical enum limited locally to0..3 plus two strict Boolean bytes; these are UI preferences only. RecipeSeen48 is not admitted because no recipe display inventory is offered. All parsers reject trailing bytes; all complete frames retain existing frame, byte, rate, envelope, poll and deadline charges.

Malformed syntax and well-formed unsupported capabilities have separate error categories. Fragmentation belongs to the existing frame decoder: incomplete frames neither consume input nor change owner state. Pure payload decoders expect complete payloads and refuse truncation.

## Evidence identities

- `IRONLEAF_PLAYTEST_FLOW_METADATA.json`: 32416 bytes, SHA256 `49eb759f444034da8b5d4721323e4ab377d5432b4511c7ba28688aec25c3ca0f`.
- `IRONLEAF_PLAYTEST_AUX_METADATA.json`: 35858 bytes, SHA256 `8f3f5e59693a8963550383951adf5c24bd3ff428494e91323b1ea353a6518f92`.
- `IRONLEAF_PLAYTEST_GAP_CODECS_METADATA.json`: 59642 bytes, SHA256 `deb96861f83e401dd75c51884443611c7db540b263480029be0e476a26242e77`.
- `IRONLEAF_PLAYER_COMMAND_FORMAT_METADATA.json`: 14286 bytes, SHA256 `133995f122fb8e93119b98de8440b60e74ff2c5e1ba82ee8ee2ae790db0b2faa`.

Supplementary finite AUX facts close the ContainerClose primitive binding: readContainerId/writeContainerId call VarInt.read/write. RecipeBookType constructor ordinals are0CRAFTING,1FURNACE,2BLAST_FURNACE,3SMOKER. These support the exact accepted enum interval and canonical default menu encoding. Tests establish original parser behavior; they do not substitute for a live client pass.

This table inventories packets, not every potential Minecraft capability. Jumping/flight, vehicles, entities/combat, crafting, containers, arbitrary item grants, commands, chat, world generation and persistence remain outside the existing finite ground-only profile unless explicitly implemented and reviewed. A live client pass on the eventual exact candidate remains necessary.

Supplementary registry scalar metadata: `IRONLEAF_PLAYTEST_REGISTRY_SCALAR_METADATA.json`, 6609 bytes, SHA256 `060e7f03c1b8fa78c7e691e5a2c08c1049060124854c58dd569bfb864a59bb13`. Its container-ID codec links to the same finite FriendlyByteBuf primitive facts.
