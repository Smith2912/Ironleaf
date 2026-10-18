# Configuration component tag synchronization

The real Java26.3 client report disconnect-2026-10-17_22.23.24-client.txt
identified a missing minecraft:is_fire tag in minecraft:damage_type while handling
clientbound/minecraft:finish_configuration. Item component initialization calls a
required tag lookup at that boundary. The former profile transmitted only two
timeline tags and block/infiniburn_overworld, so its tag map lacked that key.

The original fixed profile now sends one Tags packet containing50 tag definitions
across6 registry groups, after32 Registry Data frames and before Finish. The32
registries/45 transmitted entries, exact minecraft/core/26.3 known-pack echo,
omitted-data provenance, configuration acknowledgement and output-drain rules are
preserved. Existing frame4096, nested entries256, text4096, queued-byte and work
limits remain enforced. Added names/members are charged against outer validation
work before output allocation, as well as existing nested codec checks.

## Original finite membership policy

The new initialization_tags module defines47 additional observed initializer tag
keys. This is a finite reference audit, not proof of exhaustive client-specific
initializer closure or complete vanilla semantics. The packet regressions state
the keys independently, decode the actual production frame and check membership.

- Damage IDs come from the actual transmitted damage registry, with scoped
  name-to-ID-to-name checks. is_fire contains in_fire, campfire, on_fire, lava and
  hot_floor (IDs0,1,3,4,5 in this profile). The reference also names three fire
  types outside this profile; no IDs are invented for untransmitted entries.
  bypasses_shield covers the selected25 damage types; is_explosion is empty
  because no selected damage type belongs to that observed tag.
- Banner tag memberships are empty, consistent with the empty transmitted
  banner_pattern registry. Item repair/material and entity equipment memberships
  are intentionally empty under the original air/stone-item and player-only
  profile. These names permit required tag lookup; they do not implement the
  corresponding tools, armor, mounts or banner functionality.
- Block causes_suffocation and mineable/pickaxe contain only the two already
  qualified static block members, netherrack334 and magma_block729, using the
  existing typed raw block bindings. The other observed block tag sets are empty.
  Stone is deliberately omitted: its separately qualified state1/item1 mappings
  do not establish a raw block-registry ID. This is an explicit incomplete block
  tag policy, not a faithful projection of every reference membership. The old
  infiniburn binding remains the last tag in that same block group.
- Existing timeline tags retain their scoped transmitted-registry IDs. No tag
  receives a numeric member from another registry's ordinal space.

No reference code, resource JSON, complete registry/tag dataset or game archive
is a product/build/runtime input. Profile expansion beyond these declared
memberships requires independently qualified IDs and behavior. Named empty tags
alone do not prove all client consumers accept empty sets.

## Finite reference audit and limits

The audit used the existing official26.3 server archive as static data, SHA256
d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64,
with nested server JAR SHA256
a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6.
It inspected constant-pool tag field references in DataComponentInitializers,
Item$Properties, Items, ToolMaterial, ArmorMaterial, ArmorMaterials, Equippable
and BlockBehaviour$Properties. Field names were matched to named tag resources;
only membership questions over the finite original domains were evaluated,
with resource byte/depth/cycle bounds. No class was loaded or executed, and no
method implementation was translated into product code. Existing static block
ID evidence remains in M63_CORE_PROFILE_FACTS_RELAY.md.

The client-specific archive was not available. Constant-pool references can
overapproximate eager use and do not establish the full transitive client
initialization closure. The report proves the previous missing-key failure;
offline packet tests prove this source emits the repaired key and finite audited
set before Finish. A fresh real-client join after the parent's deployment is
still required; there is no successful spawn or gameplay claim here.

No authentication, trust, attempt, timeout, socket or cleanup gate was relaxed.
No game/reference/native execution, default-branch update or deployment was
performed for this repair.
