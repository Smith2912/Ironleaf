# Independent configuration tag review

Reviewed 2026-10-18 against base 2a5245a5. Review began on
fix/configuration-protocol-diagnostics-20261018; the final handoff branch is
fix/configuration-tag-sync-20261018, preserving the same reviewed functional
bytes. The reviewer read AGENTS.md and reviewed all changed implementation,
packet-test and policy-document paths. The saved finite reference audit and
projection were read as data; no archive/class was loaded or executed by this
reviewer. The reviewer changed only this report.

## Result

No remaining blocking source finding was identified in the reviewed bytes.
The repair emits the missing damage_type/is_fire definition and the finite
47-key initializer-reference set alongside the existing three tags. The resulting
single Tags packet has 50 definitions in six registry groups, within the existing
33-frame preview. This establishes bounded source/packet behavior, not successful
client initialization, a complete vanilla tag set, or playable compatibility.

Damage members resolve through the transmitted registry's scoped IDs and are
checked back against their names. is_fire resolves to IDs 0,1,3,4,5 in the actual
25-entry profile. The selected damage domain contains no explosion member, so
that tag is empty. Banner tags are empty in the empty transmitted banner family;
the original item/entity equipment and material sets are also explicitly empty.
They introduce no invented numeric holders. Empty named sets are a coherent
limited policy, but reference-field metadata alone does not prove every client
consumer tolerates them.

The renderer preflights every added identifier and encoded member length before
output allocation, checks payload/frame/aggregate limits, verifies the computed
tag payload length, and passes the result through the existing bounded nested
decoder and encoder. Current fixed group/tag counts fit the existing one-byte
count accounting. Outer work accounting now also covers the added groups, names
and member names. No frame, entry, text, queued-byte or work limit was raised.

Exact known-pack echo, omitted-data policy, output-drain and Finish/acknowledgment
boundaries remain intact. This diff adds no authentication, socket, cryptographic,
timeout or cleanup bypass and no game/reference asset as a runtime input.

## Findings resolved during review

1. The initial block membership included raw block ID 1 for stone without
   independent raw-block evidence. Existing M62 facts establish stone state ID 1
   and item ID 1, which cannot establish the separate block-registry ID. The final
   implementation omits stone and reuses only the existing typed netherrack 334
   and magma_block 729 bindings. The policy document explicitly records the
   resulting incomplete stone semantics. No new registration fact was invented.
2. The initial integration did not debit the added initializer tags against
   ConfigurationExchange's outer validation-work budget. The final constructor
   charges GROUPS and member names before preview allocation. A regression gives
   it exactly the former policy's allowance and requires WorkLimit refusal.

## Independent test evidence

The reviewer independently ran the installed toolchain with offline/locked
resolution and one compiler job:

    cargo test --offline --locked -j 1 -p ironleaf-java --test core_profile_preview --test configuration_exchange

Result: 22 tests passed: 18 configuration-exchange tests and four core-preview
tests. The initial PATH lacked cargo; the successful run used the parent's
existing /workspace/tooling toolchain and caches, without installation.

The packet regressions independently enumerate the observed keys, decode the
production output, check 50 tags/six groups and retained registry counts, resolve
fire IDs back to names, check empty memberships and qualified static bindings,
preserve exact echo/drain ordering, and exercise aggregate/nested/work refusals.
These are original offline Rust tests. No client, server, native crypto, reference
execution, network request, merge or deployment was performed by this reviewer.
Broader workspace/feature/Clippy checks are the parent's separate evidence.

## Remaining client gates

The recorded client report identifies a concrete missing is_fire key. The saved
constant-pool audit supplies a finite observed reference set, not an exhaustive
transitive client initializer analysis. The client-specific archive was not
available to this review. Named empty tags, omitted banner entries and incomplete
block/item/entity semantics can still expose another client requirement.

A fresh real-client connection must independently demonstrate configuration
completion, initial world visibility and the intended limited gameplay. Neither
the 22 passing tests nor this review establishes those outcomes. Further profile
members require qualified registry-scoped IDs and separately stated semantics.

## Reviewed identities

SHA256 values below identify the reviewed bytes; they do not prove client safety.

| Path | SHA256 |
| --- | --- |
| crates/ironleaf-java/src/initialization_tags.rs | c1d3a9994ff4da121fd2df828e25a02c842566a9a163f881c2bca2d0a90cdcb1 |
| crates/ironleaf-java/src/core_profile_preview.rs | 2027aa02c039c87359d9282d9183aeb5c11223bfe591f62a6986a8b414f0da4c |
| crates/ironleaf-java/src/configuration_exchange.rs | 84f621be939e4b2d3941e56584f639cae75d0c2688cb9fe33250fe9df8c94b18 |
| crates/ironleaf-java/src/lib.rs | daf4b3ed99f47732a1966193f7b414fb14e49bf7eaf6ec713df04823ada023e5 |
| crates/ironleaf-java/tests/configuration_exchange.rs | b805c9d81af9bbc45798476fee9893eac15fb3008e69ebfcb509c56fc14fcfc6 |
| crates/ironleaf-java/tests/core_profile_preview.rs | f9fbf6836f2c408206fbee52262e3c300ad64056deb0ed88b5de2e387180089e |
| docs/CONFIGURATION_TAG_SYNC.md | 0ae7b2d3871d1cc8ae5c7e89a95aa3c7495d2fd814075ffed2f64f3220c4b5fc |
