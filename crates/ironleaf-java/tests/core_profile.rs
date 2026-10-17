//! Original fixed-selection and negative-bound fixtures, not client acceptance.
use ironleaf_java::core_profile::*;
fn show(error: CoreProfileError) -> String {
    format!("{error:?}")
}
fn profile() -> Result<CandidateCoreProfile, String> {
    CandidateCoreProfile::new().map_err(show)
}

#[test]
fn exact_family_order_and_forty_five_selected_keys_have_fixed_core_provenance() -> Result<(), String>
{
    let p = profile()?;
    let families = [
        "worldgen/biome",
        "chat_type",
        "trim_pattern",
        "trim_material",
        "wolf_variant",
        "wolf_sound_variant",
        "pig_variant",
        "pig_sound_variant",
        "frog_variant",
        "cat_variant",
        "cat_sound_variant",
        "cow_sound_variant",
        "cow_variant",
        "chicken_sound_variant",
        "chicken_variant",
        "zombie_nautilus_variant",
        "painting_variant",
        "sulfur_cube_archetype",
        "dimension_type",
        "damage_type",
        "banner_pattern",
        "enchantment",
        "jukebox_song",
        "instrument",
        "test_environment",
        "test_instance",
        "dialog",
        "world_clock",
        "timeline",
        "decorated_pot_pattern",
        "block_transformer",
        "worldgen/block_state_provider",
    ];
    assert_eq!(p.registries().len(), 32);
    for (r, expected) in p.registries().iter().zip(families) {
        assert_eq!(r.registry.strip_prefix("minecraft:"), Some(expected));
    }
    assert_eq!(
        p.registries()
            .iter()
            .map(|r| r.entries.len())
            .sum::<usize>(),
        45
    );
    assert_eq!(
        p.registries()
            .iter()
            .filter(|r| r.entries.is_empty())
            .count(),
        14
    );
    for (family, key) in [
        ("worldgen/biome", "plains"),
        ("dimension_type", "overworld"),
        ("world_clock", "overworld"),
        ("wolf_variant", "pale"),
        ("wolf_sound_variant", "classic"),
        ("pig_variant", "temperate"),
        ("pig_sound_variant", "classic"),
        ("frog_variant", "temperate"),
        ("cat_variant", "tabby"),
        ("cat_sound_variant", "classic"),
        ("cow_variant", "temperate"),
        ("cow_sound_variant", "classic"),
        ("chicken_variant", "temperate"),
        ("chicken_sound_variant", "classic"),
        ("zombie_nautilus_variant", "temperate"),
        ("painting_variant", "kebab"),
    ] {
        let r = p
            .registries()
            .iter()
            .find(|r| r.registry.strip_prefix("minecraft:") == Some(family))
            .ok_or("family")?;
        assert_eq!(r.entries.len(), 1);
        assert_eq!(r.entries[0].strip_prefix("minecraft:"), Some(key));
    }
    let damage = p
        .registries()
        .iter()
        .find(|r| r.registry == "minecraft:damage_type")
        .ok_or("damage")?;
    assert_eq!(
        damage
            .entries
            .iter()
            .map(|e| e.strip_prefix("minecraft:"))
            .collect::<Vec<_>>(),
        [
            "in_fire",
            "campfire",
            "lightning_bolt",
            "on_fire",
            "lava",
            "hot_floor",
            "in_wall",
            "cramming",
            "drown",
            "starve",
            "cactus",
            "fall",
            "ender_pearl",
            "fly_into_wall",
            "out_of_world",
            "generic",
            "magic",
            "wither",
            "dragon_breath",
            "dry_out",
            "sweet_berry_bush",
            "freeze",
            "stalagmite",
            "outside_border",
            "generic_kill",
        ]
        .map(Some)
    );
    assert_eq!(
        p.provenance(),
        CoreProvenance {
            namespace: "minecraft",
            id: "core",
            version: "26.3"
        }
    );
    validate_manifest(p.registries(), p.timeline_tags(), p.dependencies()).map_err(show)?;
    Ok(())
}

#[test]
fn scoped_ordinals_resolve_only_in_their_own_registry() -> Result<(), String> {
    let p = profile()?;
    for registry in p.registries() {
        for (index, entry) in registry.entries.iter().enumerate() {
            let id = p.id(registry.registry, entry).map_err(show)?;
            assert_eq!(id.wire_id(), index as i32);
            assert_eq!(p.resolve_for(registry.registry, id).map_err(show)?, *entry);
            for other in p
                .registries()
                .iter()
                .filter(|r| r.registry != registry.registry)
            {
                assert_eq!(
                    p.resolve_for(other.registry, id),
                    Err(CoreProfileError::CrossRegistry)
                );
            }
        }
    }
    for family in [
        "minecraft:dimension_type",
        "minecraft:worldgen/biome",
        "minecraft:world_clock",
    ] {
        let r = p
            .registries()
            .iter()
            .find(|r| r.registry == family)
            .ok_or("family")?;
        assert_eq!(p.id(family, r.entries[0]).map_err(show)?.wire_id(), 0);
    }
    assert_eq!(
        p.id("minecraft:item", "minecraft:stone"),
        Err(CoreProfileError::MissingRegistry)
    );
    assert_eq!(
        p.id("minecraft:world_clock", "minecraft:missing"),
        Err(CoreProfileError::MissingEntry)
    );
    let id = p
        .id("minecraft:world_clock", "minecraft:overworld")
        .map_err(show)?;
    assert_eq!(
        p.resolve_for("minecraft:item", id),
        Err(CoreProfileError::MissingRegistry)
    );
    Ok(())
}

#[test]
fn timeline_tag_members_and_declared_dependencies_derive_from_scoped_lookups() -> Result<(), String>
{
    let p = profile()?;
    let ids = p.timeline_tag_ids("minecraft:in_overworld").map_err(show)?;
    assert_eq!(
        ids.as_slice()
            .iter()
            .map(|id| id.wire_id())
            .collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    let names = [
        "minecraft:day",
        "minecraft:early_game",
        "minecraft:moon",
        "minecraft:villager_schedule",
    ];
    for (id, name) in ids.as_slice().iter().zip(names) {
        assert_eq!(p.resolve_for(TIMELINE_REGISTRY, *id).map_err(show)?, name);
    }
    let universal = p.timeline_tag_ids("minecraft:universal").map_err(show)?;
    assert_eq!(
        universal
            .as_slice()
            .iter()
            .map(|id| id.wire_id())
            .collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(
        p.timeline_tag_ids("minecraft:missing").err(),
        Some(CoreProfileError::MissingTag)
    );
    assert_eq!(p.dependencies().len(), 7);
    for dependency in p.dependencies() {
        p.id(dependency.owner_registry, dependency.owner_entry)
            .map_err(show)?;
        match dependency.target {
            DependencyTarget::Entry { registry, entry } => {
                p.id(registry, entry).map_err(show)?;
            }
            DependencyTarget::Tag { registry, name } => {
                assert_eq!(registry, TIMELINE_REGISTRY);
                p.timeline_tag_ids(name).map_err(show)?;
            }
            DependencyTarget::StaticTag { registry, name } => {
                assert_eq!(registry, "minecraft:block");
                assert_eq!(name, "minecraft:infiniburn_overworld");
            }
        }
    }
    Ok(())
}

#[test]
fn caller_counts_and_identifier_bounds_refuse_before_pairwise_comparison() -> Result<(), String> {
    let p = profile()?;
    assert_eq!(
        validate_manifest(&[], &[], &[]),
        Err(CoreProfileError::MissingRegistry)
    );
    let mut registries = p.registries().to_vec();
    registries.push(registries[0]);
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::Bounds)
    );
    let entries = ["minecraft:plains"; 26];
    let mut registries = p.registries().to_vec();
    registries[0].entries = &entries;
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::Bounds)
    );
    let extra = ["minecraft:plains", "minecraft:extra"];
    let mut registries = p.registries().to_vec();
    registries[0].entries = &extra;
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::Bounds)
    );
    let mut tags = p.timeline_tags().to_vec();
    tags.push(tags[1]);
    assert_eq!(
        validate_manifest(p.registries(), &tags, p.dependencies()),
        Err(CoreProfileError::Bounds)
    );
    let mut tags = p.timeline_tags().to_vec();
    tags[1].entries = tags[0].entries;
    assert_eq!(
        validate_manifest(p.registries(), &tags, p.dependencies()),
        Err(CoreProfileError::Bounds)
    );
    let mut dependencies = p.dependencies().to_vec();
    dependencies.push(dependencies[0]);
    assert_eq!(
        validate_manifest(p.registries(), p.timeline_tags(), &dependencies),
        Err(CoreProfileError::Bounds)
    );
    let long = format!("minecraft:{}", "a".repeat(55));
    let mut registries = p.registries().to_vec();
    registries[31].registry = &long;
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::Identifier)
    );
    for value in ["other:world_clock", "minecraft:", "minecraft:WorldClock"] {
        assert_eq!(
            p.id(value, "minecraft:overworld"),
            Err(CoreProfileError::Identifier)
        );
    }
    Ok(())
}

#[test]
fn duplicate_family_entry_tag_and_tag_member_are_refused() -> Result<(), String> {
    let p = profile()?;
    let mut registries = p.registries().to_vec();
    registries[1].registry = registries[0].registry;
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::DuplicateRegistry)
    );
    let mut damage = p.registries()[19].entries.to_vec();
    damage[1] = damage[0];
    let mut registries = p.registries().to_vec();
    registries[19].entries = &damage;
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::DuplicateEntry)
    );
    let tags = [p.timeline_tags()[1]; 2];
    assert_eq!(
        validate_manifest(p.registries(), &tags, p.dependencies()),
        Err(CoreProfileError::DuplicateTag)
    );
    let members = [
        "minecraft:day",
        "minecraft:day",
        "minecraft:moon",
        "minecraft:villager_schedule",
    ];
    let mut tags = p.timeline_tags().to_vec();
    tags[0].entries = &members;
    assert_eq!(
        validate_manifest(p.registries(), &tags, p.dependencies()),
        Err(CoreProfileError::DuplicateEntry)
    );
    Ok(())
}

#[test]
fn missing_declared_entries_tags_and_edges_refuse_before_exact_selection() -> Result<(), String> {
    let p = profile()?;
    let mut registries = p.registries().to_vec();
    registries[27].entries = &[];
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::MissingEntry)
    );
    let mut registries = p.registries().to_vec();
    registries[18].entries = &[];
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::MissingEntry)
    );
    assert_eq!(
        validate_manifest(p.registries(), &p.timeline_tags()[..1], p.dependencies()),
        Err(CoreProfileError::MissingTag)
    );
    let mut tags = p.timeline_tags().to_vec();
    tags[0].entries = &p.timeline_tags()[0].entries[..3];
    assert_eq!(
        validate_manifest(p.registries(), &tags, p.dependencies()),
        Err(CoreProfileError::MissingEntry)
    );
    let unknown = [
        "minecraft:missing",
        "minecraft:early_game",
        "minecraft:moon",
        "minecraft:villager_schedule",
    ];
    let mut tags = p.timeline_tags().to_vec();
    tags[0].entries = &unknown;
    assert_eq!(
        validate_manifest(p.registries(), &tags, p.dependencies()),
        Err(CoreProfileError::MissingEntry)
    );
    assert_eq!(
        validate_manifest(p.registries(), p.timeline_tags(), &p.dependencies()[..6]),
        Err(CoreProfileError::MissingDependency)
    );
    let mut dependencies = p.dependencies().to_vec();
    dependencies[0].target = DependencyTarget::Entry {
        registry: "minecraft:world_clock",
        entry: "minecraft:missing",
    };
    assert_eq!(
        validate_manifest(p.registries(), p.timeline_tags(), &dependencies),
        Err(CoreProfileError::MissingEntry)
    );
    let mut dependencies = p.dependencies().to_vec();
    dependencies[1].target = DependencyTarget::Tag {
        registry: TIMELINE_REGISTRY,
        name: "minecraft:missing",
    };
    assert_eq!(
        validate_manifest(p.registries(), p.timeline_tags(), &dependencies),
        Err(CoreProfileError::MissingTag)
    );
    Ok(())
}

#[test]
fn reordered_or_extra_selection_and_existing_wrong_dependency_are_not_core_claims()
-> Result<(), String> {
    let p = profile()?;
    let mut registries = p.registries().to_vec();
    registries.swap(1, 2);
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::RegistryOrder)
    );
    let entries = ["minecraft:unknown"];
    let mut registries = p.registries().to_vec();
    registries[4].entries = &entries;
    assert_eq!(
        validate_manifest(&registries, p.timeline_tags(), p.dependencies()),
        Err(CoreProfileError::EntrySelection)
    );
    let mut dependencies = p.dependencies().to_vec();
    dependencies[0].target = DependencyTarget::Entry {
        registry: "minecraft:worldgen/biome",
        entry: "minecraft:plains",
    };
    assert_eq!(
        validate_manifest(p.registries(), p.timeline_tags(), &dependencies),
        Err(CoreProfileError::DependencyMismatch)
    );
    let wrong = ["minecraft:day"];
    let mut tags = p.timeline_tags().to_vec();
    tags[1].entries = &wrong;
    assert_eq!(
        validate_manifest(p.registries(), &tags, p.dependencies()),
        Err(CoreProfileError::TagSelection)
    );
    Ok(())
}

#[test]
fn static_block_binding_preserves_exact_names_ids_and_namespace_without_dynamic_aliases()
-> Result<(), String> {
    let p = profile()?;
    let bindings = p.static_tag_bindings();
    assert_eq!(bindings.len(), 1);
    let binding = bindings[0];
    assert_eq!(binding.registry, "minecraft:block");
    assert_eq!(binding.name, "minecraft:infiniburn_overworld");
    assert_eq!(
        binding.members.iter().map(|v| v.name()).collect::<Vec<_>>(),
        ["minecraft:netherrack", "minecraft:magma_block"]
    );
    let ids = binding
        .members
        .iter()
        .map(|v| v.raw_block_id())
        .collect::<Vec<_>>();
    assert_eq!(ids, [334, 729]);
    validate_static_tag(binding.registry, binding.name, &ids).map_err(show)?;
    for ids in [
        &[][..],
        &[334][..],
        &[729, 334][..],
        &[334, -1][..],
        &[1, 1][..],
    ] {
        assert_eq!(
            validate_static_tag(binding.registry, binding.name, ids),
            Err(CoreProfileError::StaticBinding)
        );
    }
    assert_eq!(
        validate_static_tag(binding.registry, binding.name, &[334, 729, 1]),
        Err(CoreProfileError::Bounds)
    );
    for registry in [
        "minecraft:item",
        "minecraft:world_clock",
        "minecraft:block_state",
    ] {
        assert_eq!(
            validate_static_tag(registry, binding.name, &[334, 729]),
            Err(CoreProfileError::StaticBinding)
        );
    }
    assert_eq!(
        validate_static_tag(binding.registry, "minecraft:missing", &[334, 729]),
        Err(CoreProfileError::StaticBinding)
    );
    let mut dependencies = p.dependencies().to_vec();
    dependencies[6].target = DependencyTarget::StaticTag {
        registry: "minecraft:item",
        name: binding.name,
    };
    assert_eq!(
        validate_manifest(p.registries(), p.timeline_tags(), &dependencies),
        Err(CoreProfileError::StaticBinding)
    );
    Ok(())
}
