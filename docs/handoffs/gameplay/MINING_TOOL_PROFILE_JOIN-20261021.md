# Finite mining profile and numerical join

This isolated change joins the accepted sim tool-profile component to the existing
ordinary mining-rate kernel. It starts from accepted source
`ed6bf59236c32b6ab8cb3ae041eded0703698884` on the new branch
`codex/local-mining-profile-join-20261021`. B569, the prior accepted worktree,
catalog02ee and the full release packet remain preserved.

## Behavior and authority

The new public `mining_rates::ordinary_profile_mining_rate` receives hardness,
`HeldTool`, `MiningTarget` and existing `MiningModifiers`. It asks the accepted
sim resolver for base speed and harvest eligibility, validates the speed through
the existing speed type, then calls `ordinary_mining_rate`. The numerical kernel,
modifier stage order, binary32 operations and bounded threshold search are
unchanged. The existing resolved-speed API remains available.

Profile refusal is represented by `MiningRateError::ToolProfile(ToolProfileError)`;
no error becomes a default speed, guessed harvest result or unrelated numerical
failure. The profile is validated before numerical evaluation even for instant
or unbreakable hardness. Valid profiles retain existing numerical errors and
instant/unbreakable behavior. The joined function returns numerical rates only;
it does not authorize an action or award loot, wear or statistics.

The existing closed `cobblestone_rate(CobblestoneTool,grounded)` helper now uses
the joined function. Its result signature stays `Result<MiningRate,MiningRateError>`.
It supplies its existing controlled semantic facts: hardness2, ordinary block,
correct tool required, hand or unchanged stock stone pickaxe, pickaxe-mineable
membership yes and incorrect-for-stone membership no. Hand needs no tag facts.
The supplied ground state and existing default modifiers are retained.

This joins behavior into the actual original resource-yard assembly:
`ironleaf-playtest-host/src/resource_yard.rs::cobblestone_timing` already calls
that helper for hand/tool and ground/air contexts. It derives START-relative STOP
and full completion deadlines from those rates. That caller is unchanged; no
host/playtest/storage/authentication source is edited. No new native held item,
block state, registry ID or item mapping is admitted.

The explicit selected facts remain a closed controlled-policy assertion. They
are not proof of an initialized registry/tag-pack closure or live stack identity.
The broader joined API accepts the same finite family/component scope as the
accepted resolver; callers still own its facts, current context and action gates.

## Expected finite timing and tests

The16 source-derived selected stone/cobblestone cases use hand and seven stock
pickaxes, dry grounded survival with no effects/efficiency. New integration tests
pass those cases through the joined API and assert both full and STOP intervals.
The existing numerical tests remain unchanged as independent prior authority.

| Controlled cobblestone case | Full credited ticks | STOP credited ticks |
|---|---:|---:|
| Hand, grounded | 200 | 140 |
| Stone pickaxe, grounded | 15 | 11 |
| Hand, airborne | 1000 | 700 |
| Stone pickaxe, airborne | 75 | 53 |

START-relative deltas are each count minus1. The new helper test also checks the
actual binary32 threshold products immediately before/at each boundary. STOP
acceptance is distinct from full completion and nominal full duration.

Other new tests cover independent efficient speed/drop denial, required versus
unrequired harvest, all modifier stages delegated to the same kernel, mismatched
family/tier facts, missing/unknown tags, modified/unknown components, exceptional
or unknown blocks and unsupported family refusals. Typed errors are asserted for
timed, instant and unbreakable inputs. Valid-profile numerical error cases remain
explicit. Actual existing yard regressions exercise trusted ticks, airborne
retiming, cancellation, delayed harvest, pickups/placement, conservation/custody
and output-failure paths. Their exact executed results belong to the qualification
receipts for the frozen candidate; test descriptions are not pass evidence.

## Retained reference and provenance

Workspace/checkout AGENTS and the standing reference index/manifest were read
first. Existing selected facts and the accepted component handoff were reused;
no new facts packet, complete catalog extraction or reference execution occurred.
The existing private26.3 source is pinned by the index to
`70d6596173e53d4191e0b815ccc6f1af45bda098`.

Fresh actual Windows ordinary-file length/SHA256 checks preceded43 bounded source
lines for this join:

| Retained file | Bytes | SHA256 | Span |
|---|---:|---|---|
| net/minecraft/world/entity/player/Player.java | 78142 | `cfa15a8c4e6bf2e557203bc178e6b31a2946909b496dd3c9b1969b8fba1dcfd0` | 591–623 |
| net/minecraft/world/level/block/state/BlockBehaviour.java | 60329 | `dd976e137bc02d5be63d0777e714a10b8bfacfd61b918247ffa6d9654f795f05` | 321–330 |

These selected methods support separate correct-tool eligibility and the retained
modifier/divisor order. Stock family/tier/component facts and independent rule
resolution remain those in accepted `MINING_TOOL_PROFILE-20261021.md` and outer
`LOCAL_MINING_STATS_FACTS-20261020.json` (SHA256
`86cd1cd07e63821a4d65ac2424096cd388bd1c47d85fe79a64b06985e91e24e7`).
This is original composition of existing original modules from finite behavioral
facts. No decompiled implementation, registry dataset, JAR or asset enters the
product/build/runtime. Existing exposure is preserved; no clean-room claim.

## Limits

No complete blockstate hardness/override, effective tag, TOOL-item/component or
statistic catalog is established. Exceptional tools/blocks, broader modifiers,
actual wear/loot/stat callbacks, initialized native identity and real-client
acceptance remain separate gates. Existing delayed-source discrepancy is not
resolved by this join, and existing custody/output/save authority is unchanged.
No main promotion, merge, deployment, live-save action or release packet change
is performed. Combined full-workspace qualification belongs to the later exact
integrated milestone; scoped local checks qualify only this candidate.
