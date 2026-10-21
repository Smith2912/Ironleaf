# Finite mining-tool profile

This original source-only addition resolves empty hand and unmodified stock
pickaxe, axe, shovel and hoe profiles for seven materials. It does not activate
any host/session route. Base B569 and accepted catalog02ee remain preserved on
their original branches; this candidate is isolated on
`codex/local-mining-tool-profile-20261021`.

## Contract

`ironleaf_sim::mining_tools::resolve_mining_tool` accepts a semantic held-tool
profile and a target context. The caller must establish ordinary block behavior,
the correct-tool requirement, current unmodified stock components and effective
target memberships in the selected family mineable tag and material incorrect
tag. Family/tier identity must match the supplied membership facts. These public
facts represent caller assertions; they are not runtime identity certificates.

The result separates base speed, TOOL correct-for-drops and ordinary harvest
eligibility. A matching incorrect tag denies correct-for-drops without erasing
efficient speed. A block that does not require a correct tool can be harvest
eligible even when TOOL correct-for-drops is false. Actual loot is separate.

| Material | Efficient speed | Maximum stock durability |
|---|---:|---:|
| Wood | 2 | 59 |
| Stone | 4 | 131 |
| Copper | 5 | 190 |
| Iron | 6 | 250 |
| Diamond | 8 | 1561 |
| Gold | 12 | 32 |
| Netherite | 9 | 2031 |

No mineable match uses speed1. Stock metadata supplies component damage1 and
creative-destruction permission true; these are component values, not actual wear
or creative action authorization. Maximum durability does not imply that many
blocks remain, especially with existing damage, enchantments or callbacks.

An empty hand needs no tag facts: speed1, correct-for-drops false, and harvest
eligibility only when the resolved block requirement permits it. `Hand` means an
empty hand, not an arbitrary held item guessed to lack a TOOL component.

Unresolved block behavior/requirement/memberships, missing or mismatched tag
profiles, modified or unknown components, special block behavior, swords, shears
and other families return explicit errors. No unknown becomes an empty tag or a
default material. Swords/shears are intentionally named refusals because their
component and damage behavior differs from these four families.

## Numerical seam and finite coverage

The existing `ironleaf-integration/src/mining_rates.rs` remains unchanged. A
future caller can validate `result.base_speed` through `ResolvedToolSpeed::new`,
translate `harvest_eligible` to the existing eligibility enum, then supply known
hardness/modifiers. The sim crate does not depend on integration and introduces
no second timer or float-threshold calculation.

The prior selected stone/cobblestone baseline has hand plus seven pickaxes,
ordinary survival, stock components, dry grounded player, no effects or
efficiency. Its source-derived full credited ticks are:

| Target | Hand | Wood | Stone | Copper | Iron | Diamond | Gold | Netherite |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Cobblestone, hardness2 | 200 | 30 | 15 | 12 | 10 | 8 | 5 | 7 |
| Stone, hardness1.5 | 150 | 23 | 12 | 9 | 8 | 6 | 4 | 5 |

Those16 source-derived vectors remain finite expectations. New tests check their
profile inputs/outputs; they do not repeat the timer or establish native bindings.
The four-family parameter space accepts resolved membership facts but supplies
no axe/shovel/hoe block catalog. No new concrete block/tag closure is claimed.

Six original tests cover 28 supported family/tier profiles, independent
mineable/denial/requirement combinations, the16 baseline profile inputs, hand
requirements, unsupported component/family refusals and unknown/mismatched tag
refusals. Test source is implemented; actual check results belong to the external
qualification receipts for the exact frozen commit, not this document's prose.

## Reference and provenance

The workspace owner requires retained-reference-first study. Workspace/checkout
AGENTS, `reference-first-guidance-candidate/docs/SERVER_REFERENCE_INDEX.md` and
its manifest were read. Actual local ordinary-file metadata and SHA256 were
verified before selected source projections from the retained26.3 reference,
expected commit `70d6596173e53d4191e0b815ccc6f1af45bda098`:

| Retained file | Bytes | SHA256 | Actual source spans |
|---|---:|---|---|
| ToolMaterial.java | 5019 | `956fd9e468247f827eb7124930d9d86ddddb5f21bebf250afeccae3df2e8c0c8` | 20–53 |
| component/Tool.java | 3891 | `ecb1f87034b5424d7c9c2fd2d5d717283dc6b5ccd5e3e5a3efae6342aabed6b0` | 20–76 |
| Item.java | 36625 | `3010ab510a1049bd13c61b5fe03ca621ab1f2d170c3ee76c0fc445e9ca4b5dc9` | 507–538 |

Paths are beneath `net/minecraft/world/item/` in the retained private Windows
root. The ToolMaterial projection requested beyond its actual end; the extra
printed empty rows were not source. The actual study covers123 source lines.

Finite facts: ToolMaterial22–37 supplies material properties and independent
incorrect/efficient behavior; Tool25–55 establishes separate speed/drop lookup;
Item512–535 establishes the four selected family mineable tags. Sword differences
are recorded in ToolMaterial44–47. This is behavioral study, not a direct
translation of the source algorithm or a copied registry dataset.

Existing `LOCAL_MINING_STATS_FACTS-20261020.json` (SHA256
`86cd1cd07e63821a4d65ac2424096cd388bd1c47d85fe79a64b06985e91e24e7`)
and accepted catalog02ee provide the prior16 vectors and unresolved coverage
contract. Existing reference exposure is preserved; no clean-room claim is made.
No reference source/JAR/assets/dataset enters the product or build/runtime graph.

## Remaining gates

The smallest proposed behavior join is the existing
`ironleaf-integration/src/mining_rates.rs::cobblestone_rate` closed
`CobblestoneTool::{Hand,StonePickaxe}` policy. Integration already depends on sim.
That helper can obtain base speed/harvest from this resolver using its existing
explicit selected cobblestone facts: ordinary behavior, requires-correct-tool,
stock stone pickaxe, pickaxe-mineable yes, incorrect-for-stone no. An empty hand
needs no tags. Keep hardness2 and authoritative grounded/default modifier context
in the current numerical helper. The current yard caller is
`ironleaf-playtest-host/src/resource_yard.rs`.

This would reuse a closed controlled-policy assertion, not derive any initialized
registry ID or certify an effective loaded tag closure. Resolver errors must be
propagated explicitly, including any necessary policy error wrapper and caller
adaptation; no unwrap, silent fallback or substitution into unrelated numeric
errors. The next assignment would need to authorize those integration/caller
paths and test unchanged ground/air START/full/STOP intervals plus refusal/error
propagation. No new reference runtime is needed for that finite original join;
native ID/pack/client proof remains open. None of these paths is edited here.

All-block break times require the complete state/hardness/override catalog,
effective pack/tag closure and exact current tool components. Runtime item/block
IDs, component patches, special tools/blocks, modifiers, lifecycle, drops, wear,
statistics, save/output ownership and actual native-client acceptance remain
separate. This resolver neither implements a statistic owner nor proves a full
tool or block catalog. No deployment, save action, reference execution or release
packet change is authorized or performed.
