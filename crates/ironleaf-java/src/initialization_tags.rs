//! Original finite playtest component-tag policy. See docs/CONFIGURATION_TAG_SYNC.md.
//! These are supported-domain memberships, not complete vanilla tag definitions.
use crate::core_profile::CandidateCoreProfile;

pub(crate) enum Members {
    Empty,
    Damage(&'static [&'static str]),
    EnvironmentDamage,
    Blocks,
    Pickaxe,
    Axe,
    Shovel,
}
pub(crate) struct Tag {
    pub name: &'static str,
    pub members: Members,
}
pub(crate) struct Group {
    pub registry: &'static str,
    pub tags: &'static [Tag],
}
macro_rules! empty {
    ($name:literal) => {
        Tag {
            name: concat!("minecraft:", $name),
            members: Members::Empty,
        }
    };
}

// Static item/entity memberships are deliberately empty in this original profile:
// only air/stone items and the player entity are implemented. Empty banner tags
// agree with the empty transmitted banner_pattern registry. Presence is required
// for eager component construction even when a supported member set is empty.
pub(crate) const GROUPS: &[Group] = &[
    Group {
        registry: "minecraft:banner_pattern",
        tags: &[
            empty!("pattern_item/bordure_indented"),
            empty!("pattern_item/creeper"),
            empty!("pattern_item/field_masoned"),
            empty!("pattern_item/flow"),
            empty!("pattern_item/flower"),
            empty!("pattern_item/globe"),
            empty!("pattern_item/guster"),
            empty!("pattern_item/mojang"),
            empty!("pattern_item/piglin"),
            empty!("pattern_item/skull"),
        ],
    },
    Group {
        registry: "minecraft:damage_type",
        tags: &[
            Tag {
                name: "minecraft:bypasses_shield",
                members: Members::EnvironmentDamage,
            },
            empty!("is_explosion"),
            Tag {
                name: "minecraft:is_fire",
                members: Members::Damage(&[
                    "minecraft:in_fire",
                    "minecraft:campfire",
                    "minecraft:on_fire",
                    "minecraft:lava",
                    "minecraft:hot_floor",
                ]),
            },
        ],
    },
    Group {
        registry: "minecraft:entity_type",
        tags: &[
            empty!("can_equip_harness"),
            empty!("can_equip_saddle"),
            empty!("can_wear_horse_armor"),
            empty!("can_wear_nautilus_armor"),
        ],
    },
    Group {
        registry: "minecraft:item",
        tags: &[
            empty!("copper_tool_materials"),
            empty!("diamond_tool_materials"),
            empty!("gold_tool_materials"),
            empty!("iron_tool_materials"),
            empty!("netherite_tool_materials"),
            empty!("repairs_chain_armor"),
            empty!("repairs_copper_armor"),
            empty!("repairs_diamond_armor"),
            empty!("repairs_gold_armor"),
            empty!("repairs_iron_armor"),
            empty!("repairs_leather_armor"),
            empty!("repairs_netherite_armor"),
            empty!("repairs_turtle_helmet"),
            empty!("repairs_wolf_armor"),
            empty!("stone_tool_materials"),
            empty!("wooden_tool_materials"),
        ],
    },
    // Selected cold/warm chicken definitions name these dynamic biome tags.
    // The sole transmitted biome (plains) belongs to neither observed set.
    Group {
        registry: "minecraft:worldgen/biome",
        tags: &[
            empty!("spawns_cold_variant_farm_animals"),
            empty!("spawns_warm_variant_farm_animals"),
        ],
    },
    // Existing infiniburn_overworld is appended to this group by the preview.
    Group {
        registry: "minecraft:block",
        tags: &[
            Tag {
                name: "minecraft:causes_suffocation",
                members: Members::Blocks,
            },
            empty!("incorrect_for_copper_tool"),
            empty!("incorrect_for_diamond_tool"),
            empty!("incorrect_for_gold_tool"),
            empty!("incorrect_for_iron_tool"),
            empty!("incorrect_for_netherite_tool"),
            empty!("incorrect_for_stone_tool"),
            empty!("incorrect_for_wooden_tool"),
            Tag {
                name: "minecraft:mineable/axe",
                members: Members::Axe,
            },
            empty!("mineable/hoe"),
            Tag {
                name: "minecraft:mineable/pickaxe",
                members: Members::Pickaxe,
            },
            Tag {
                name: "minecraft:mineable/shovel",
                members: Members::Shovel,
            },
            empty!("sword_efficient"),
            empty!("sword_instantly_mines"),
            // Nested tag keys named by the selected transformer definitions.
            // Their unsupported original block memberships remain explicit.
            empty!("air"),
            empty!("turns_into_dirt_path"),
            empty!("turns_into_farmland"),
        ],
    },
];

pub(crate) struct Resolved {
    ids: [i32; 25],
    len: usize,
}
impl Resolved {
    pub fn as_slice(&self) -> &[i32] {
        &self.ids[..self.len]
    }
}
impl Tag {
    pub fn member_names(
        &self,
        profile: &CandidateCoreProfile,
    ) -> Result<&'static [&'static str], ()> {
        match &self.members {
            Members::Empty => Ok(&[]),
            Members::Blocks => Ok(&["minecraft:netherrack", "minecraft:magma_block"]),
            Members::Pickaxe => Ok(&[
                "minecraft:netherrack",
                "minecraft:magma_block",
                "minecraft:stone",
                "minecraft:cobblestone",
            ]),
            Members::Axe => Ok(&[
                "minecraft:oak_planks",
                "minecraft:oak_log",
                "minecraft:crafting_table",
            ]),
            Members::Shovel => Ok(&["minecraft:grass_block", "minecraft:dirt"]),
            Members::Damage(names) => Ok(names),
            Members::EnvironmentDamage => {
                let names = profile
                    .registries()
                    .iter()
                    .find(|r| r.registry == "minecraft:damage_type")
                    .ok_or(())?
                    .entries;
                // Preserve the qualified environmental set; the appended spear
                // holder is required by item components but does not bypass shields.
                let (last, environment) = names.split_last().ok_or(())?;
                if *last != "minecraft:spear" || environment.len() != 25 {
                    return Err(());
                }
                Ok(environment)
            }
        }
    }

    pub fn resolve(&self, registry: &str, profile: &CandidateCoreProfile) -> Result<Resolved, ()> {
        let mut result = Resolved {
            ids: [0; 25],
            len: 0,
        };
        match &self.members {
            Members::Empty => {}
            Members::Blocks | Members::Pickaxe => {
                if registry != "minecraft:block" {
                    return Err(());
                }
                // Retain the existing shared block members. Only the pickaxe
                // tag adds the reviewed raw block IDs for stone and cobblestone.
                let binding = profile.static_tag_bindings().first().ok_or(())?;
                if binding.registry != registry || binding.members.len() != 2 {
                    return Err(());
                }
                for (index, member) in binding.members.iter().enumerate() {
                    result.ids[index] = member.raw_block_id();
                }
                result.len = binding.members.len();
                if matches!(self.members, Members::Pickaxe) {
                    result.ids[2..4].copy_from_slice(&[1, 12]);
                    result.len = 4;
                }
            }
            Members::Axe => {
                if registry != "minecraft:block" {
                    return Err(());
                }
                result.ids[..3].copy_from_slice(&[13, 51, 250]);
                result.len = 3;
            }
            Members::Shovel => {
                if registry != "minecraft:block" {
                    return Err(());
                }
                result.ids[..2].copy_from_slice(&[8, 9]);
                result.len = 2;
            }
            members => {
                if registry != "minecraft:damage_type" {
                    return Err(());
                }
                if !matches!(members, Members::Damage(_) | Members::EnvironmentDamage) {
                    return Err(());
                }
                let names = self.member_names(profile)?;
                if names.len() > result.ids.len() {
                    return Err(());
                }
                for (index, name) in names.iter().enumerate() {
                    let id = profile.id(registry, name).map_err(|_| ())?;
                    if profile.resolve_for(registry, id).map_err(|_| ())? != *name {
                        return Err(());
                    }
                    result.ids[index] = id.wire_id();
                }
                result.len = names.len();
            }
        }
        Ok(result)
    }
}
