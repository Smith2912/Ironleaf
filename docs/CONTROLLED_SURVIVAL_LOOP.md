# Controlled survival core: source milestone

Base: `3b18f63e91f811e93a8e1c927810c08292bccdbf`.
Branch: `codex/controlled-survival-loop-20261019`.
This document describes an offline original model. Native Java 26.3/protocol777
menu wiring, disk reconnect, compatibility facts and client acceptance remain
open. No deployment or legacy save/profile migration is included.

## Ownership and reuse

The integration owner allocated exactly this document, sim `crafting.rs` and
its tests/export, integration `controlled_survival.rs` and its tests/export.
ROOT's placement worker owns the separate eight projection paths. The
qualification chat owns its independent public host acceptance regression.
World generation and release/save operations stay with their current owners.

The compositor reuses `Inventory`, `InventorySession`, `ToolWear`, `GroundItems`,
`ChunkEditor::stage_changed` and existing transaction/close semantics. It does
not weaken `MiningResources` to accept foreign items or reinterpret legacy8 or
material64 budgets. A new explicit profile distinguishes log, stone, cobble,
planks and table internally. Wire registry IDs remain absent.

## Implemented contracts and focused evidence

Windows offline/locked `-j1` focused tests passed: sim crafting3/3,
integration controlled_survival6/6 (including24 successful placement combinations
and8 unavailable-neighbor refusal combinations inside those tests). Formatting
and strict all-target Clippy for both packages passed. The model-test Cargo
process33552 and Clippy process29312 have retained start/exit0/stopped records
outside the source worktree, alongside stdout/stderr logs named
`survival-core-*-first-20261019.*`. The quick crafting test completed before a
PID observation could capture it; its actual compile/test output and exit0 were
retained. These checks used this worktree's own target cache, not placement's.
No native client, listener, game/reference executable or live save was exercised.

Fresh admission has an empty inventory. Tests gather three authored logs by
timed mining and delayed ground pickup, craft twelve planks through real input
slots, consume four planks for a table, two planks for four sticks, three planks
and two sticks for one wooden pick, then mine four stone cells. Three cobble and
two sticks produce one stone pick; the remaining cobble builds one block.
The test ends with exact world/inventory/menu/ground/sequence snapshot reopen.
There are no item grants in this progression test or fresh production API.
Separate synthetic edge fixtures deliberately populate trusted snapshots.

Recipes require exact occupied cells, support translated 2x2 patterns in 3x3,
reject extra ingredients and consume one unit per required cell. A result is
computed from actual inputs; no persistent result stack can be extracted twice.
Output is one server-selected storage slot, with complete capacity admission.
`PreparedCraft` and `PreparedSurvival` publish no owner changes until commit.
Discarding them models output refusal. Success advances the retained revision;
old revisions and non-increasing/negative sequences refuse without mutation.

The controlled core has 46 internal slots: storage0..36, nine grid cells36..45,
offhand45. The 2x2 player grid uses36,37,39,40; other inputs must be empty to craft
without a reachable table. This is an explicit NEW internal layout, not the
legacy41-slot or any native menu numbering. A native adapter must translate
menus and retain both cursor and inputs across failed close/disconnect.

Mining captures exact target/state/world revision/selected slot/held stack and
trusted clock. Early completion, cancelled/reconnected attempts, changed tool,
stale sequence and repeated finish cannot mutate. Hand mining stone produces
no cobble; suitable wood/stone picks do. Wear is held in `ToolWear`; an exhausted
tool disappears. Drops use existing bounded custody and ten trusted intervals
of pickup delay; full storage leaves the drop untouched. Pickup routes only to
ordinary storage, merges before empty slots, and stages capacity and removal
together. Per-stack material capacity is64; worn tools have capacity1.

Placement checks an existing support, exact checked face offset, reach, empty
target, supported item and explicit main/offhand source. Only one staged world
command and one item debit commit. Tests cover six faces, both hands, negative
coordinates/Y, valid cells0/15, refusal into an unavailable adjacent chunk,
support identity, exact one-cell difference, replay and snapshot reopen. This
one-resident-chunk core deliberately refuses unavailable neighbor chunks; it
does not claim multi-chunk interaction support.

## Facts, provenance and limits

All new Rust and fixtures are original. No other server implementation, archive,
asset, decompiled body or generated registry data was imported. Existing license,
third-party notices and exposure records remain unchanged.

Mojang's public [How to craft](https://www.minecraft.net/en-us/article/how-craft)
(read2026-10-19, article2023-06-05) confirms wood->four planks and four
planks->one table, inventory-grid input and nearby pickup/full-inventory basics.
This supplies broad recipe requirements only, not a versioned native protocol
specification. Other finite selected requirements in this original core
(sticks4, pick ingredient shapes, wood59/stone131 wear) need the integration
owner's pinned26.3 fact qualification before being advertised as native parity.
The existing qualified stone131 yard requirement is reused; no new registry ID
is guessed from an enum ordinal. Mining durations are explicit caller policy;
tests use tiny synthetic intervals3/9/4/2. They establish timing enforcement and
tool selection, not 26.3 physics/mining parity.

The compositor's integer anchor, five-block reach sphere and one-cell body
exclusion are original offline policy. They are not a replacement for the
existing native fractional body, speed/collision and authentication checks.
Its snapshot is trusted in-memory custody only. It has no disk codec, durable
generation fence, authentication, network admission or actual client packets.
Transient table/mining intent cancels on restore; stored grid/cursor survives.

## Integration gates

1. Reproduce and qualify ROOT's independent placement projection correction.
   Initial chunk, correction updates and resumed chunk must agree without
   disguising a second authoritative mutation. No approved pickaxe release bundle.
2. Resolve actual3b flat-walk/sprint step-limit and double-break/reappear reports
   with framed regressions and observed clock/output ordering. Do not infer that
   a model pass proves a client fix. Preserve strict auth/sequence/speed bounds.
3. Qualify finite26.3 item/block IDs, ingredient/wear/timing facts and menu/action
   fields. Add explicit new supported profile and native multi-material projection.
4. Bind the recipe result to actual player/table menu requests, server state
   predictions, cursor/result-click rules and complete preencoded output. Add
   framed/split/stale/replay/full storage/cancel/disconnect/failed-output tests.
5. Integrate dedicated save schema/profile with exact disk generation fencing;
   never reset/reinterpret a legacy save, inventory, authentication or source
   budget. ROOT owns save preservation and deployment decisions. Generation4
   from the latest real3b playtest must not be overwritten by older generation3.
6. Run approved focused and broader final exact-commit checks and independent
   acceptance, then real Java26.3 client checklist below.

## Player checklist after owner-approved native candidate

- Gather logs with empty hands; verify pickups and inventory counts.
- Craft planks, sticks and table; check exact debits/results and cancel safely.
- Place/open the table; craft a wooden pick; mine stone and collect cobble.
- Craft the stone pick, verify durability, and build with one block per debit.
- Place via each face and both hands near negative/chunk-edge cells; support
  stays unchanged in geometry and appearance. Walk/sprint normally on flat floor.
- Disconnect/rejoin: world, inputs, cursor, tools/wear and remaining stacks agree;
  no extra items or recreated starter resources. Pending mining is cancelled.

This checklist is not executed client evidence.
