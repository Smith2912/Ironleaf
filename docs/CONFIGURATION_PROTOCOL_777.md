# Protocol 777 configuration

The `overworld-multiplayer` worker sends the **Ironleaf** brand, optional
server links, the `minecraft:vanilla` feature flag, then the
`minecraft/core/26.3` known-pack offer. Set `IRONLEAF_BUG_REPORT_URL` to a
public HTTPS URL to include the built-in Bug Report link. Leave it unset to
omit the packet. The worker accepts an ASCII DNS host and a URL of at most
2,048 bytes. The URL is visible to players.

Protocol 777 status responses advertise `enforcesSecureChat: false` because
Ironleaf accepts unsigned chat. The explicit status options API supports
omission or either boolean. Online login authentication is independent.

## Registry negotiation

Only the exact single offered tuple permits the full profile to omit values.
For any other well-formed selection, including an empty list, the server
trusts no client pack. It serializes an unnamed network NBT root for each
of the 432 entries in the same 32 Registry Data packets. The server takes
keys and order from its own plan. The two clocks are unit records, and
block transformers have list roots. Both paths send the same 15 tag groups,
including all three point-of-interest tags. The smaller, fixed diagnostic
profile still requires its exact echo.

Inline dimension types advertise skylight only for the Overworld and
Overworld Caves, matching Ironleaf’s lighting engine. The historical core
data enables skylight in the End. Clients that accept the core pack still
use their local dimension definitions.

The exchange prepares the replacement before publishing bytes. A malformed
reply or failed conversion leaves it waiting for Known Packs. Call
`output_plan()` after selection for the selected stream size. Finish remains
a separate write boundary, and the peer must acknowledge it. The full profile
caps the queue at 512 KiB, each frame body at 256 KiB, a registry payload
at 128 KiB, and each NBT root at 64 KiB and depth 16. The tag decoder budgets
15 groups, 773 tags and 19,662 member IDs in aggregate and retains the
4,096 limit per list.

## Evidence and scope

The registry definitions are original Rust constructors. Their finite field,
identifier, scalar and membership facts use the in-tree core profile, the
full exchange tables, and the same historical 26.3 data reference used by
`crates/ironleaf-java/tests/parity_phase_a.rs` (commit `2b0e90a6`, under
`assets/datapack/data/minecraft/`). No historical implementation, resource
files, game archive, or asset is needed to build or serve the fallback.
The network definitions describe client data. Server simulation and world
generation have their own implementations.

`inline_configuration` compares core and inline output with and without
compression, validates every root, checks representative values and POI IDs,
and exercises partial writes and queue rejection. The playtest-host test
`compressed_configuration_startup_and_empty_packs` checks the production
startup packet sequence. These tests establish wire coverage. Exact vanilla
client interpretation of all fields and a full authenticated vanilla client
join remain external acceptance checks.
