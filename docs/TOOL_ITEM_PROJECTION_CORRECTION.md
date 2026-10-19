# Controlled 26.3 tool projection correction

The live ca7 client displayed brown concrete slab in hotbar slot 2, where the
original resource model owns a stone pickaxe. The old static item calculation
counted only ordinary Item declarations. It omitted 14 colour collections and
10 copper collections before the pickaxe, so its declaration ordinal 733 was
incorrectly treated as the wire registry ID. Old tests reused that number and
did not establish client item identity. Their passing results do not override
the observed wrong item.

The separately admitted finite correction at private reference commit
70d6596173e53d4191e0b815ccc6f1af45bda098 counts the collections' eager callback
order: 14 times 16 plus 10 times 8 additional registrations. A source-order
cursor and a separate preceding-count calculation both yield pickaxe 1037.
The cursor also places the concrete-slab collection at 721 through 736; its
brown member is index 12, matching the independent client tooltip at 733.
AIR 0, stone 1 and cobblestone 62 remain finite prefix controls. This is a
selected static derivation with recorded initialization/callback assumptions,
not a generated registry import or initialized-registry capture.

The corrected scalar is held by ToolProjection and used together by the trusted
yard producer, bootstrap admission and native resource-template admission.
Internal tool 24, durability 131, material 23, block state 9, source budgets,
stack policies, authentication and output-before-commit behavior are unchanged.
Gameplay and ground-item projection already derive item numbers from this
trusted projection. Saved records hold internal item/wear/resource custody;
they do not hold wire 733. No record migration, refill or inventory grant occurs.
Artificial controller fixtures retain their explicitly arbitrary 733 mapping;
they are not native item-identity tests.

Three original native simulations reject 733 before projection credits change,
assert literal 1037 for both trusted yard profiles, and earn a harvest before
moving a worn tool to offhand, retaining a cursor and delayed ground item, and
round-tripping the actual v3 codec/resume path. They assert unchanged custody,
ledger, motion and capacity, with corrected offhand output and no refill.
The rejection test failed against the old guard before the production fix;
all three then passed. The existing framed mining and worn-tool click fixtures
now use the independently derived 1037 literal. Full final-commit qualification
and a real-client pickaxe/mining/harvest/reconnect retest remain separate gates.

The outside-product correction relay is
selected-item-id-static-correction-70d65961.json, 13290 bytes, SHA256
021e41fea549bb799ca1d648e560b0b571dd8b9f56d7845372b90da9af746c00.
It supersedes only the selected wrong numeric binding in the preserved
tool-stack-policy-facts-70d65961.json relay, SHA256
069f218ef83543ff686a1ff7b7e28c4da6d1899787f6c39abd1c71efe2e04994.
No reference body, generated registry, asset or executable is imported. The
receipt retains historical exposure and an unnecessary 22-line same-class
helper read; neither is erased or represented as necessary or clean-room work.

This fixes one controlled tool identity. Crafting recipes/results, other tool
and item behavior, full Minecraft movement and exact world generation remain
unfinished or unverified. No merge, deployment, save restoration or completed
client acceptance is implied by this source correction.
