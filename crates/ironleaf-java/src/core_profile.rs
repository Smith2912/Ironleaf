//! Original fixed selection from finite M63 and component-holder audit facts.
//! This is a 108-key manifest, not entry-value data, client-safe registry closure,
//! authentication, a negotiation receipt or permission to finish configuration.
//! Nine empty families are a bounded candidate policy, not exhaustive client
//! safety proof. Reviewed static block IDs remain distinct from profile ordinals.
pub const REGISTRY_COUNT: usize = 32;
pub const ENTRY_COUNT: usize = 108;
const MAXIMUM_REGISTRY_ENTRIES: usize = 26;
pub const TIMELINE_REGISTRY: &str = "minecraft:timeline";
const IDENTIFIER_BYTES: usize = 64;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistrySpec<'a> {
    pub registry: &'a str,
    pub entries: &'a [&'a str],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineTagSpec<'a> {
    pub registry: &'a str,
    pub name: &'a str,
    pub entries: &'a [&'a str],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyTarget<'a> {
    Entry { registry: &'a str, entry: &'a str },
    Tag { registry: &'a str, name: &'a str },
    StaticTag { registry: &'a str, name: &'a str },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HolderDependency<'a> {
    pub owner_registry: &'a str,
    pub owner_entry: &'a str,
    pub target: DependencyTarget<'a>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreProvenance {
    pub namespace: &'static str,
    pub id: &'static str,
    pub version: &'static str,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreProfileError {
    Bounds,
    Identifier,
    DuplicateRegistry,
    DuplicateEntry,
    DuplicateTag,
    MissingRegistry,
    MissingEntry,
    MissingTag,
    MissingDependency,
    RegistryOrder,
    EntrySelection,
    TagSelection,
    DependencyMismatch,
    CrossRegistry,
    StaticBinding,
}
/// Only source-reviewed raw block-registry members can be constructed here.
/// This type is deliberately separate from dynamic ScopedId and state/item IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticBlockMember {
    name: &'static str,
    raw_block_id: i32,
}
impl StaticBlockMember {
    pub fn name(self) -> &'static str {
        self.name
    }
    pub fn raw_block_id(self) -> i32 {
        self.raw_block_id
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticTagSpec {
    pub registry: &'static str,
    pub name: &'static str,
    pub members: &'static [StaticBlockMember],
}
const STATIC_TAGS: [StaticTagSpec; 1] = [StaticTagSpec {
    registry: "minecraft:block",
    name: "minecraft:infiniburn_overworld",
    members: &[
        StaticBlockMember {
            name: "minecraft:netherrack",
            raw_block_id: 334,
        },
        StaticBlockMember {
            name: "minecraft:magma_block",
            raw_block_id: 729,
        },
    ],
}];
/// Read-only outgoing namespace/order/value check for the one reviewed binding.
/// It does not accept custom core provenance or infer state/item registry IDs.
pub fn validate_static_tag(
    registry: &str,
    name: &str,
    members: &[i32],
) -> Result<(), CoreProfileError> {
    if members.len() > 2 {
        return Err(CoreProfileError::Bounds);
    }
    identifier(registry)?;
    identifier(name)?;
    if registry != STATIC_TAGS[0].registry || name != STATIC_TAGS[0].name || members != [334, 729] {
        return Err(CoreProfileError::StaticBinding);
    }
    Ok(())
}
const REGISTRIES: [RegistrySpec<'static>; REGISTRY_COUNT] = [
    RegistrySpec {
        registry: "minecraft:worldgen/biome",
        entries: &["minecraft:plains"],
    },
    RegistrySpec {
        registry: "minecraft:chat_type",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:trim_pattern",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:trim_material",
        entries: &[
            "minecraft:amethyst",
            "minecraft:copper",
            "minecraft:diamond",
            "minecraft:emerald",
            "minecraft:gold",
            "minecraft:iron",
            "minecraft:lapis",
            "minecraft:netherite",
            "minecraft:quartz",
            "minecraft:redstone",
            "minecraft:resin",
        ],
    },
    RegistrySpec {
        registry: "minecraft:wolf_variant",
        entries: &["minecraft:pale"],
    },
    RegistrySpec {
        registry: "minecraft:wolf_sound_variant",
        entries: &["minecraft:classic"],
    },
    RegistrySpec {
        registry: "minecraft:pig_variant",
        entries: &["minecraft:temperate"],
    },
    RegistrySpec {
        registry: "minecraft:pig_sound_variant",
        entries: &["minecraft:classic"],
    },
    RegistrySpec {
        registry: "minecraft:frog_variant",
        entries: &["minecraft:temperate"],
    },
    RegistrySpec {
        registry: "minecraft:cat_variant",
        entries: &["minecraft:tabby"],
    },
    RegistrySpec {
        registry: "minecraft:cat_sound_variant",
        entries: &["minecraft:classic"],
    },
    RegistrySpec {
        registry: "minecraft:cow_sound_variant",
        entries: &["minecraft:classic"],
    },
    RegistrySpec {
        registry: "minecraft:cow_variant",
        entries: &["minecraft:temperate"],
    },
    RegistrySpec {
        registry: "minecraft:chicken_sound_variant",
        entries: &["minecraft:classic"],
    },
    RegistrySpec {
        registry: "minecraft:chicken_variant",
        entries: &["minecraft:temperate", "minecraft:cold", "minecraft:warm"],
    },
    RegistrySpec {
        registry: "minecraft:zombie_nautilus_variant",
        entries: &["minecraft:temperate"],
    },
    RegistrySpec {
        registry: "minecraft:painting_variant",
        entries: &["minecraft:kebab"],
    },
    RegistrySpec {
        registry: "minecraft:sulfur_cube_archetype",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:dimension_type",
        entries: &["minecraft:overworld"],
    },
    RegistrySpec {
        registry: "minecraft:damage_type",
        entries: &[
            "minecraft:in_fire",
            "minecraft:campfire",
            "minecraft:lightning_bolt",
            "minecraft:on_fire",
            "minecraft:lava",
            "minecraft:hot_floor",
            "minecraft:in_wall",
            "minecraft:cramming",
            "minecraft:drown",
            "minecraft:starve",
            "minecraft:cactus",
            "minecraft:fall",
            "minecraft:ender_pearl",
            "minecraft:fly_into_wall",
            "minecraft:out_of_world",
            "minecraft:generic",
            "minecraft:magic",
            "minecraft:wither",
            "minecraft:dragon_breath",
            "minecraft:dry_out",
            "minecraft:sweet_berry_bush",
            "minecraft:freeze",
            "minecraft:stalagmite",
            "minecraft:outside_border",
            "minecraft:generic_kill",
            "minecraft:spear",
        ],
    },
    RegistrySpec {
        registry: "minecraft:banner_pattern",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:enchantment",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:jukebox_song",
        entries: &[
            "minecraft:11",
            "minecraft:13",
            "minecraft:5",
            "minecraft:blocks",
            "minecraft:bounce",
            "minecraft:cat",
            "minecraft:chirp",
            "minecraft:creator",
            "minecraft:creator_music_box",
            "minecraft:far",
            "minecraft:lava_chicken",
            "minecraft:mall",
            "minecraft:mellohi",
            "minecraft:otherside",
            "minecraft:pigstep",
            "minecraft:precipice",
            "minecraft:relic",
            "minecraft:stal",
            "minecraft:strad",
            "minecraft:tears",
            "minecraft:wait",
            "minecraft:ward",
        ],
    },
    RegistrySpec {
        registry: "minecraft:instrument",
        entries: &["minecraft:ponder_goat_horn"],
    },
    RegistrySpec {
        registry: "minecraft:test_environment",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:test_instance",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:dialog",
        entries: &[],
    },
    RegistrySpec {
        registry: "minecraft:world_clock",
        entries: &["minecraft:overworld"],
    },
    RegistrySpec {
        registry: "minecraft:timeline",
        entries: &[
            "minecraft:day",
            "minecraft:early_game",
            "minecraft:moon",
            "minecraft:villager_schedule",
        ],
    },
    RegistrySpec {
        registry: "minecraft:decorated_pot_pattern",
        entries: &[
            "minecraft:angler",
            "minecraft:archer",
            "minecraft:arms_up",
            "minecraft:blade",
            "minecraft:brewer",
            "minecraft:burn",
            "minecraft:danger",
            "minecraft:explorer",
            "minecraft:flow",
            "minecraft:friend",
            "minecraft:guster",
            "minecraft:heart",
            "minecraft:heartbreak",
            "minecraft:howl",
            "minecraft:miner",
            "minecraft:mourner",
            "minecraft:plenty",
            "minecraft:prize",
            "minecraft:scrape",
            "minecraft:sheaf",
            "minecraft:shelter",
            "minecraft:skull",
            "minecraft:snort",
        ],
    },
    RegistrySpec {
        registry: "minecraft:block_transformer",
        entries: &["minecraft:axe", "minecraft:hoe", "minecraft:shovel"],
    },
    RegistrySpec {
        registry: "minecraft:worldgen/block_state_provider",
        entries: &[],
    },
];
const TAGS: [TimelineTagSpec<'static>; 2] = [
    TimelineTagSpec {
        registry: TIMELINE_REGISTRY,
        name: "minecraft:in_overworld",
        entries: &[
            "minecraft:day",
            "minecraft:early_game",
            "minecraft:moon",
            "minecraft:villager_schedule",
        ],
    },
    TimelineTagSpec {
        registry: TIMELINE_REGISTRY,
        name: "minecraft:universal",
        entries: &["minecraft:villager_schedule"],
    },
];
const DEPENDENCIES: [HolderDependency<'static>; 7] = [
    HolderDependency {
        owner_registry: "minecraft:dimension_type",
        owner_entry: "minecraft:overworld",
        target: DependencyTarget::Entry {
            registry: "minecraft:world_clock",
            entry: "minecraft:overworld",
        },
    },
    HolderDependency {
        owner_registry: "minecraft:dimension_type",
        owner_entry: "minecraft:overworld",
        target: DependencyTarget::Tag {
            registry: "minecraft:timeline",
            name: "minecraft:in_overworld",
        },
    },
    HolderDependency {
        owner_registry: "minecraft:timeline",
        owner_entry: "minecraft:day",
        target: DependencyTarget::Entry {
            registry: "minecraft:world_clock",
            entry: "minecraft:overworld",
        },
    },
    HolderDependency {
        owner_registry: "minecraft:timeline",
        owner_entry: "minecraft:early_game",
        target: DependencyTarget::Entry {
            registry: "minecraft:world_clock",
            entry: "minecraft:overworld",
        },
    },
    HolderDependency {
        owner_registry: "minecraft:timeline",
        owner_entry: "minecraft:moon",
        target: DependencyTarget::Entry {
            registry: "minecraft:world_clock",
            entry: "minecraft:overworld",
        },
    },
    HolderDependency {
        owner_registry: "minecraft:timeline",
        owner_entry: "minecraft:villager_schedule",
        target: DependencyTarget::Entry {
            registry: "minecraft:world_clock",
            entry: "minecraft:overworld",
        },
    },
    HolderDependency {
        owner_registry: "minecraft:dimension_type",
        owner_entry: "minecraft:overworld",
        target: DependencyTarget::StaticTag {
            registry: "minecraft:block",
            name: "minecraft:infiniburn_overworld",
        },
    },
];
fn identifier(value: &str) -> Result<(), CoreProfileError> {
    if value.len() > IDENTIFIER_BYTES
        || !value.starts_with("minecraft:")
        || value.len() == "minecraft:".len()
        || !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_:/.-".contains(&b))
    {
        return Err(CoreProfileError::Identifier);
    }
    Ok(())
}
fn lookup(
    registries: &[RegistrySpec<'_>],
    registry: &str,
    entry: &str,
) -> Result<(usize, usize), CoreProfileError> {
    identifier(registry)?;
    identifier(entry)?;
    let family = registries
        .iter()
        .position(|r| r.registry == registry)
        .ok_or(CoreProfileError::MissingRegistry)?;
    let index = registries[family]
        .entries
        .iter()
        .position(|e| *e == entry)
        .ok_or(CoreProfileError::MissingEntry)?;
    Ok((family, index))
}
/// Bounded read-only comparison against this exact fixed candidate. Success
/// returns no profile, authentication capability or arbitrary-core approval.
/// Dependencies describe only the supplied holder/tag graph, not actual values.
pub fn validate_manifest(
    registries: &[RegistrySpec<'_>],
    tags: &[TimelineTagSpec<'_>],
    dependencies: &[HolderDependency<'_>],
) -> Result<(), CoreProfileError> {
    if registries.len() > REGISTRY_COUNT
        || tags.len() > TAGS.len()
        || dependencies.len() > DEPENDENCIES.len()
    {
        return Err(CoreProfileError::Bounds);
    }
    // Bound every caller slice and identifier before pairwise comparisons.
    let mut entries = 0;
    for registry in registries {
        if registry.entries.len() > MAXIMUM_REGISTRY_ENTRIES {
            return Err(CoreProfileError::Bounds);
        }
        entries += registry.entries.len();
        if entries > ENTRY_COUNT {
            return Err(CoreProfileError::Bounds);
        }
        identifier(registry.registry)?;
        for entry in registry.entries {
            identifier(entry)?;
        }
    }
    let mut members = 0;
    for tag in tags {
        if tag.entries.len() > 4 {
            return Err(CoreProfileError::Bounds);
        }
        members += tag.entries.len();
        if members > 5 {
            return Err(CoreProfileError::Bounds);
        }
        identifier(tag.registry)?;
        identifier(tag.name)?;
        for entry in tag.entries {
            identifier(entry)?;
        }
    }
    for dependency in dependencies {
        identifier(dependency.owner_registry)?;
        identifier(dependency.owner_entry)?;
        match dependency.target {
            DependencyTarget::Entry { registry, entry } => {
                identifier(registry)?;
                identifier(entry)?;
            }
            DependencyTarget::Tag { registry, name }
            | DependencyTarget::StaticTag { registry, name } => {
                identifier(registry)?;
                identifier(name)?;
            }
        }
    }
    for (family, registry) in registries.iter().enumerate() {
        if registries[..family]
            .iter()
            .any(|r| r.registry == registry.registry)
        {
            return Err(CoreProfileError::DuplicateRegistry);
        }
        for (index, entry) in registry.entries.iter().enumerate() {
            if registry.entries[..index].contains(entry) {
                return Err(CoreProfileError::DuplicateEntry);
            }
        }
    }
    if registries.len() != REGISTRY_COUNT {
        return Err(CoreProfileError::MissingRegistry);
    }
    for (index, tag) in tags.iter().enumerate() {
        if tags[..index]
            .iter()
            .any(|t| t.registry == tag.registry && t.name == tag.name)
        {
            return Err(CoreProfileError::DuplicateTag);
        }
        for (entry_index, entry) in tag.entries.iter().enumerate() {
            if tag.entries[..entry_index].contains(entry) {
                return Err(CoreProfileError::DuplicateEntry);
            }
            lookup(registries, tag.registry, entry)?;
        }
    }
    if tags.len() != TAGS.len() {
        return Err(CoreProfileError::MissingTag);
    }
    for expected in TAGS {
        let actual = tags
            .iter()
            .find(|t| t.registry == expected.registry && t.name == expected.name)
            .ok_or(CoreProfileError::MissingTag)?;
        if actual.entries.len() < expected.entries.len() {
            return Err(CoreProfileError::MissingEntry);
        }
    }
    for dependency in dependencies {
        lookup(
            registries,
            dependency.owner_registry,
            dependency.owner_entry,
        )?;
        match dependency.target {
            DependencyTarget::Entry { registry, entry } => {
                lookup(registries, registry, entry)?;
            }
            DependencyTarget::Tag { registry, name } => {
                identifier(registry)?;
                identifier(name)?;
                if !tags
                    .iter()
                    .any(|t| t.registry == registry && t.name == name)
                {
                    return Err(CoreProfileError::MissingTag);
                }
            }
            DependencyTarget::StaticTag { registry, name } => {
                validate_static_tag(
                    registry,
                    name,
                    &[
                        STATIC_TAGS[0].members[0].raw_block_id(),
                        STATIC_TAGS[0].members[1].raw_block_id(),
                    ],
                )?;
            }
        }
    }
    if dependencies.len() != DEPENDENCIES.len() {
        return Err(CoreProfileError::MissingDependency);
    }
    for (actual, expected) in registries.iter().zip(REGISTRIES) {
        if actual.registry != expected.registry {
            return Err(CoreProfileError::RegistryOrder);
        }
        if actual.entries.len() < expected.entries.len() {
            return Err(CoreProfileError::MissingEntry);
        }
        if actual.entries != expected.entries {
            return Err(CoreProfileError::EntrySelection);
        }
    }
    if entries != ENTRY_COUNT {
        return Err(CoreProfileError::EntrySelection);
    }
    if tags != TAGS {
        return Err(CoreProfileError::TagSelection);
    }
    if dependencies != DEPENDENCIES {
        return Err(CoreProfileError::DependencyMismatch);
    }
    Ok(())
}

/// Family-scoped profile ordinal; not a stock raw ID, permission or identity.
/// Private fields prevent arbitrary construction. Use resolve_for at consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopedId {
    family: u8,
    index: u8,
}
impl ScopedId {
    pub fn wire_id(self) -> i32 {
        i32::from(self.index)
    }
}
#[derive(Debug)]
pub struct TagIds {
    ids: [ScopedId; 4],
    length: usize,
}
impl TagIds {
    pub fn as_slice(&self) -> &[ScopedId] {
        &self.ids[..self.length]
    }
}
/// No caller data or mutable manifest is admitted by this constructor.
#[derive(Debug)]
pub struct CandidateCoreProfile {
    _private: (),
}
impl CandidateCoreProfile {
    pub fn new() -> Result<Self, CoreProfileError> {
        validate_manifest(&REGISTRIES, &TAGS, &DEPENDENCIES)?;
        Ok(Self { _private: () })
    }
    pub fn registries(&self) -> &'static [RegistrySpec<'static>] {
        &REGISTRIES
    }
    pub fn provenance(&self) -> CoreProvenance {
        CoreProvenance {
            namespace: "minecraft",
            id: "core",
            version: "26.3",
        }
    }
    pub fn timeline_tags(&self) -> &'static [TimelineTagSpec<'static>] {
        &TAGS
    }
    pub fn dependencies(&self) -> &'static [HolderDependency<'static>] {
        &DEPENDENCIES
    }
    pub fn static_tag_bindings(&self) -> &'static [StaticTagSpec] {
        &STATIC_TAGS
    }
    pub fn id(&self, registry: &str, entry: &str) -> Result<ScopedId, CoreProfileError> {
        let (family, index) = lookup(&REGISTRIES, registry, entry)?;
        Ok(ScopedId {
            family: family as u8,
            index: index as u8,
        })
    }
    pub fn resolve_for(
        &self,
        registry: &str,
        id: ScopedId,
    ) -> Result<&'static str, CoreProfileError> {
        identifier(registry)?;
        let family = REGISTRIES
            .iter()
            .position(|r| r.registry == registry)
            .ok_or(CoreProfileError::MissingRegistry)?;
        if usize::from(id.family) != family {
            return Err(CoreProfileError::CrossRegistry);
        }
        REGISTRIES[family]
            .entries
            .get(usize::from(id.index))
            .copied()
            .ok_or(CoreProfileError::MissingEntry)
    }
    pub fn timeline_tag_ids(&self, name: &str) -> Result<TagIds, CoreProfileError> {
        identifier(name)?;
        let tag = TAGS
            .iter()
            .find(|t| t.name == name)
            .ok_or(CoreProfileError::MissingTag)?;
        let initial = self.id(TIMELINE_REGISTRY, "minecraft:day")?;
        let mut ids = [initial; 4];
        for (index, entry) in tag.entries.iter().enumerate() {
            ids[index] = self.id(tag.registry, entry)?;
        }
        Ok(TagIds {
            ids,
            length: tag.entries.len(),
        })
    }
}
const _: () = assert!(core::mem::size_of::<ScopedId>() == 2);
const _: () = assert!(core::mem::size_of::<TagIds>() <= 24);
