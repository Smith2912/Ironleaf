# M41 nested configuration source review

Read-only review covers `crates/ironleaf-java/src/configuration_nested.rs` and ten
independently authored bodies in `tests/configuration_nested.rs`. Parent and world
production reviews have no remaining correction; world and simulation read every
fixture/helper without correction. The parent frame adapter and all three of its
fixture bodies were also independently reviewed without correction.

Parent identified a writer-budget issue in an early source draft: public captured
list iterators could parse with their original high limits before the current
writer refused. Render now uses private Readers with the CURRENT shared budget,
including all nested levels. The first/fill passes also initially reset work;
the final count pass checks second-pass allowance before allocation and fill
inherits remaining work. Entries/text/root/node quotas remain per logical packet.
No captured high-policy iteration precedes current writer validation.

Root prefix windows precharge bytes*(depth+3) before structural/lazy traversal,
cap node traversal by remaining nodes and reduce strings by remaining text quota.
The structural root plus every name/String body receives modified UTF-8 validation.
Malformed or over-budget input returns no borrowed packet and acknowledges no
external reader position. Public views remain private-constructed, immutable,
ordered and fallible on iteration; their caller-repeated work is per invocation.

Independent literal expectations: registry has three text bytes/two schema entries
plus root window2*(8+3), giving27 decode units and54 combined writer units;
26/53 refuse. Tags have one group/two tags/three IDs plus three text bytes,
giving9 per pass and18 total;17 refuses. Ten bodies also cover duplicate/order
preservation, borrowed pointer identity, aggregate node/byte/text refusal across
two roots, presence rather than TAG_End, UUID/Boolean normalization, MUTF raw zero,
surrogate units and invalid four-byte leads, report32 and field caps, truncation,
depth and hash limits. These are source-derived assertions, not measured results.

All five payloads are pure reference candidates, with no configuration state,
registry semantics, prompt schema, authentication or transport activation. This
team executes no compiler, helper, test, filesystem scenario, callback, provider,
network or game runtime. Parent alone performs compile-only checks and publication.
