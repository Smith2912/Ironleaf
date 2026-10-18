# Independent component holder review

Reviewed the working-tree change on `fix/configuration-component-holders-20261018`
against base `b86ddb2bc82fdc18d460ba0ac53cc23b7b68eac7` on 2026-10-18.
This review was performed by a separate reviewer agent. No blocking finding was
identified in the reviewed change. This is source and bounded offline test
evidence; it is not a successful client configuration or gameplay receipt.

## Scope and findings

Reviewed both changed source modules, all three changed test files,
`CONFIGURATION_COMPONENT_HOLDERS.md` and the appended provenance disclosure.
Also checked the unchanged renderer preflight, exchange work traversal and host
use of the actual output-plan cipher update count.

The authored 108-entry selection matches the finite observed holder set:
11 trim materials, 22 jukebox songs, 23 decorated pot patterns, one instrument,
three block transformers, three chicken variants and spear. Temperate already
existed, so these 64 requirements add 63 entries. Numeric jukebox identifiers
are `11`, `13` and `5`. Existing chicken and damage ordinals remain stable.
The packet regression decodes actual omitted-value Registry Data frames, checks
every required key and exact selected family counts, and rejects removal of each
of the 64 required holders. It explicitly checks redstone and retained empty
trim_pattern selection.

The prior shield-bypass policy still resolves the original 25 damage names;
appended spear is excluded. The exact manifest validation, checked spear suffix
and checked environmental length prevent silently changing this policy when the
fixed profile changes. The unchanged 25-member tag storage remains sufficient.

The five added tag names produce 55 definitions in seven groups. Independent
bounded metadata inspection confirms the three transformer tag references.
A separate bounded query over seven named biome-tag resources confirms that
neither chicken biome tag contains plains, including their named child tags.
Their empty projection over the sole transmitted biome is supported. Empty
transformer block memberships remain an explicitly limited original policy;
they do not establish vanilla tool semantics.

The renderer still preflights exact payload/frame sizes, checks the actual nested
codec limits and checks encoded tag size before returning output. Existing
exchange traversal charges the added registry names, entries, tag names and
members before output allocation. The internal exact-manifest family ceiling is
26; packet entry, frame/text, work, queue and lifetime limits were not enlarged.
The 33-frame preview is preserved. The larger output requires four cipher
updates under the existing output-plan calculation; the host derives this
quantity rather than using the old test's constant three.

Exact known-pack echo and provenance, tag/output drain before separate Finish,
and Finish acknowledgement boundaries remain enforced. Authentication, socket
custody and cleanup code were not changed. No new dependency, reference archive,
entry-value JSON or registry dataset was added to the product graph.

The earlier reviewer suggestion to test exact holder sets rather than only the
108-entry total is resolved by the independent `COMPONENT_HOLDERS` test table,
decoded packet assertions and all-required-holder removal regression.

## Independent verification

Ran with the installed Rust toolchain, offline locked dependencies and one build
job:

```text
cargo test --offline --locked -j 1 -p ironleaf-java --test core_profile --test core_profile_preview --test configuration_exchange
```

Result: 32 passed, zero failed: eight core profile, six preview and 18 exchange
tests. This ran original Rust tests only; no game/reference/native execution,
network request, merge or deployment occurred.

Independent reference evidence remains outside the product tree:
`/workspace/IRONLEAF_COMPONENT_HOLDER_REVIEW_AUDIT.json`,
`/workspace/IRONLEAF_COMPONENT_HOLDER_TRANSITIVE_REVIEW.json` and
`/workspace/IRONLEAF_COMPONENT_HOLDER_BIOME_REVIEW.json`. Archive hashes were
verified before the bounded metadata inspections. Constant-pool references are
an overapproximation of possible requirements, not proof of eager runtime use.
SmithingTemplateItem metadata supplied no named trim-pattern holder requirement;
PotDecorations references builtin ItemIds.BRICK, not a dynamic pot-pattern BRICK
entry. Server context providers and loot keys do not by themselves establish
additional synchronized holder requirements. Reference-value excerpt exposure
is disclosed accurately in the implementation document.

## Reviewed SHA256 values

| File | SHA256 |
| --- | --- |
| crates/ironleaf-java/src/core_profile.rs | 02a3718d1a59f4812ac59b9a66dab9f27c11df3f6df8ee84a41cc85e09433d5a |
| crates/ironleaf-java/src/initialization_tags.rs | b766dd0b131995921a877c89a297ed86f666947c15fc14d253f051c32476c593 |
| crates/ironleaf-java/tests/core_profile.rs | 0914b82cd3d8c22239e85fa4c451453343d01b38c7b77e50abe0c4bdc98a0925 |
| crates/ironleaf-java/tests/core_profile_preview.rs | 94aefaf2bba810fa6369838cd46eec2395b24c52eca2597db8dab0fd6b88e8ab |
| crates/ironleaf-java/tests/configuration_exchange.rs | f0285cdea1a145685a07a9f709f3d1f49dda3580237e7ef52691ab634cfa2ba2 |
| docs/CONFIGURATION_COMPONENT_HOLDERS.md | a8e0fc4277d49224fda0a7b4ec6862bdd7895049bf014e5ba8d68cf3d2899f67 |
| docs/PROVENANCE.md | 20f55133ca2fa3777eee0a510ff2267f574958173e171749bd13089c9a360acf |

## Remaining gates

The supplied client report establishes the old missing redstone holder. Offline
tests establish the revised packet content and rejection behavior. They do not
establish complete client-specific or transitive initialization closure. The
client-specific archive was unavailable; the finite shared server metadata audit
does not replace actual client verification. An authorized fresh client run must
confirm configuration completion, world visibility and supported gameplay.
Optional empty registries, unsupported static tag memberships and unimplemented
gameplay remain stated compatibility gaps. This review grants no merge or
deployment authority and makes no clean-room or legal-clearance claim.
