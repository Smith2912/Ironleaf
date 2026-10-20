# Survival cloud continuation checkpoint (20 October 2026 UTC)

This is an original-source WIP handoff, not a tested or deployable release. The
owner approved staged migration; the parent chat creates the continuation. Keep
this local lane frozen until the parent confirms the cloud has accepted it. Do
not independently create a task, environment, deployment or replacement worker.

## First read and verify

Read the canonical existing reference index and manifest on private guidance
commit `55331382113787f95046f3745ded44bb0dbe9192`:
`docs/SERVER_REFERENCE_INDEX.md` and `docs/SERVER_REFERENCE_MANIFEST.json`.
This is a standing instruction for every current and future Ironleaf agent.
Check relevant existing retained reference facts before compatibility work. Reuse
verified Ironleaf components instead of implementing another custody/mining owner.

The existing reference repository is private `Smith2912/minecraft-server-reference`,
commit `70d6596173e53d4191e0b815ccc6f1af45bda098`, prefix
`reference/26.3/src/`. Use the existing authenticated private connector and verify
actual access in the cloud; Windows paths do not establish Linux availability.
Version: Minecraft Java 26.3, protocol 777, world data 5023, Java 25. The retained
version.json is 422 bytes, SHA256
`70444a856374443fbd57e4b23e9acfdd50309b25906ced3e3cf658abf25dd3ae`.
Do not upload proprietary source/JAR/assets to this product, build or runtime,
download/decompile a new copy, or execute the reference. The prior V5 runtime
attempt is consumed. Preserve licensing, attribution and previous exposure records.

The saved cloud environment reportedly starts at old `5c30cbe7`. Explicitly fetch
and check out `codex/native-survival-host-actions-20261020`, then verify the full
handoff commit supplied by the parent. Do not continue from the saved default.

## Exact original source and status

Source checkpoint `9809a364cbe2cc402a190ceac8a07fe20fd8d149`, parent
`08b4b4b97c5f210743093e8409f292c45b76e8c2`, preserves the two allocated paths:

- `crates/ironleaf-host/src/slice.rs`: Git blob
  `a469e602ed3179fa0a690ffdb741d63fdfcd005f`.
- `crates/ironleaf-host/tests/controlled_actions.rs`: Git blob
  `8eb965b1b0be6623deb4d843fc744a14b9a760c6`.

Seven forwards reuse the same FractionalSurvival owner and its original prepared
mining/inventory guards. There is no new owner, mutation escape, clock or kernel.
The four proposed tests exercise an earned synthetic-profile progression through
both picks, actual pickup, main/offhand build and terminal reopen; real C1 output
quota refusal/discard/retry; start/pending/cancel/stale held state; and legacy-mode
refusal without losing custody. These tests have NOT been compiled or run.
Formatting, focused tests, lint and broader checks for this delta are NOT RUN.
The source is deliberately preserved byte-for-byte from its earlier freeze;
formatting remains pending. No test pass is implied by committing it.

## Ownership and next concrete action

Coordinate before any edit or compiler. ROOT integration/release/save owner is
chat `01a15207-287d-7dc1-87f3-59ede6a8aa72`; qualification/compiler coordinator is
`01a15653-fa88-7f51-81df-787d02871412`. The staged-migration parent is
`01a156b3-14bb-751b-854e-887bdb9330e7`.

The qualifier exclusively owns the active 405 movement/mining repair in
`live405-cadence-repair-candidate`. Real-client rubberbanding, double breaking and
slow mining were observed in 405; synthetic passes do not supersede that failure.
Do not duplicate its dispatcher/tick/continuity diagnosis or merge it yourself.
C3d remains frozen with compiler allocation ZERO. Next: accept and verify this
checkpoint plus essential non-repository receipts; obtain the integration owner's
bounded resumption assignment and compiler slot after the repair milestone;
then format and compile the existing four tests, repair only allocated defects,
run coherent affected checks and submit exact evidence for independent review.
Use explicit installed Rust 1.99.0, offline/locked, one compiler job and owned
cache/target/process receipts after allocation. No installs or environment changes.
Global Rust maximum is two, current ownership must be freshly coordinated.

Our source ownership is only the two Rust paths above plus this original handoff
note. C5 resident checkpoint/store/session adapter, terrain/worldgen, native
controller/menu activation, release, Railway and saves retain their existing
owners. No shared editor, store, live or default-branch edits are authorized here.

## Existing accepted pieces to reuse

A2 authority/crafting: `656dad89a4d7962b0cc978778845fd79c25f376e`.
C0 immutable live snapshot: `12122b257cb53cf38fa87f12a0d99be3b89a5ec2`.
C1 finite wire projection: `382e6b363c19ceffb8765e995c821c27ed7da779`.
C2 pure storage bridge: `8ab321e74ece410b452de91f51f2e1d664bd4e0f`.
C3a same-owner adoption: `ad45ef9d19c718b47bbe5a4f8e485315e60a141c`.
C3c complete config binding: `aed2bb2c3bff313ac6e2fbe96f309443710dd3f6`.
C3b immutable mining/wear matrix: `3e448986049fe20636c63d089eb934e2fdd80763`;
combined no-drop/tool-exhaustion regression successor
`55d2ef6de699e4f4fa605354ab9b9bb1363747e3`.
Composed bridge/matrix gate accepted separately at
`93892d89c7b8f6fa46ea4123bca84fa2882da0bc`.

These were component validations; they do not prove current native/client
activation or this unvalidated C3d delta. Placement repair is separately reviewed
`691ab37df08c8c596ee0ec2192df022ed7e79922`; its authoritative single-cell tests and
wire projection consistency must not be confused with an original live packet
capture. Preserve the already approved pickaxe release boundary.

## New finite menu facts and transfer limits

The original external fact packet is
`native-survival-menu-finite-facts-70d65961-20261020.json`, 13734 bytes, SHA256
`d4eb27f2a8243a1ea43277ab58f400c93d0709736bb166acf027a83f1210bd69`.
Only six selected retained files were studied; body projection was 14582 of 16384
allowed bytes. No foreign source body is in the packet or this repository.

Player menu: result0, 2x2 input1..4, armor5..8, storage9..35, hotbar36..44,
offhand45. Table: result0, 3x3 input1..9, storage10..36, hotbar37..45; no offhand
slot in that constructor. Table slot45 must not reuse player offhand mapping.
Result is derived by server recipe matching. Content packet has authoritative
optional ItemStack list plus separate cursor; click packet carries HashedStack
predictions, with declared changed-map cap128. OpenScreen uses container ID,
MENU registry codec, then trusted component title. Actual numeric menu/packet IDs,
primitive codec internals and full click-handler/input-consumption semantics are
still unproved by this finite study; never infer IDs from declaration order.

The original finite-facts packet is included beside this note as
`native-menu-finite-facts-70d65961-20261020.json`; its byte/hash pin above is
unchanged. It contains only original fact summaries and provenance, no source
bodies. The parent approved this minimal private-branch text fallback. There is
no essential nonreconstructible binary required to continue: the Rust source,
this note and finite facts are committed; prior bulky evidence and exact raw
freeze archives remain local and may be transferred later through a supported
private route. This local catalog has no general Library uploader, but that does
not block this source/text handoff. No Library IDs were invented. Credentials,
live saves, proprietary reference source/JARs and caches are excluded.

## Real-client checklist after integration and approval

1. Gather wood and collect drops; craft planks, sticks and a table with exact input
   consumption and output counts; craft and equip a wooden pickaxe without grants.
2. Mine stone with expected timing, wear and drops; collect cobblestone, transfer
   stacks and craft/equip a stone pickaxe, including full-inventory refusals.
3. Place one cobblestone on every supported face using each hand at negative and
   chunk-edge coordinates; only the target changes, support stays intact and one
   item is consumed. Retry/repeated packets must not duplicate mutations/items.
4. Cancel/reopen crafting and disconnect/reconnect with cursor, grid, inventory,
   world and tools preserved; continue mining/building without restoring old saves.

This checklist is pending authenticated 26.3 client testing. Preserve current live
save generation5 and all authentication/security rules. No reset, deployment,
new reference runtime or live-data change is part of this handoff.
