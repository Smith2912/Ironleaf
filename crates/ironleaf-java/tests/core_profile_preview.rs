//! Original immutable preview fixtures; no client, network or authentication run.
use ironleaf_java::{
    configuration::{ConfigurationLimits, KnownPacks},
    configuration_frame::{
        CandidateConfigurationPayload, decode_candidate_clientbound_configuration_frame,
    },
    configuration_nested::{ClientboundNested, NestedLimits},
    core_profile::CandidateCoreProfile,
    core_profile_preview::*,
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::frame::{FrameLimits, decode_uncompressed};

const ECHO: &[u8] = b"\x01\x09minecraft\x04core\x0426.3";
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn limits() -> CorePreviewLimits {
    CorePreviewLimits {
        maximum_output_bytes: 65536,
        maximum_frames: PREVIEW_FRAMES,
        frame: FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 4096,
            maximum_rest_bytes: 0,
            maximum_cookie_bytes: 0,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 4096,
            maximum_entries: 256,
            maximum_text_bytes: 4096,
            maximum_nbt_bytes: 0,
            maximum_nbt_nodes: 0,
            maximum_work_units: 65536,
            nbt: NbtLimits {
                maximum_bytes: 0,
                maximum_depth: 1,
                maximum_tags: 0,
                maximum_collection_length: 0,
                maximum_string_bytes: 0,
            },
        },
    }
}
fn echo(bytes: &[u8]) -> Result<KnownPacks<'_>, String> {
    KnownPacks::from_encoded(bytes, 64).map_err(show)
}

#[test]
fn exact_offer_and_all_registry_omissions_plus_initialization_tag_bindings() -> Result<(), String> {
    let preview = CoreProfilePreview::new().map_err(show)?;
    let offer = preview.offer(limits()).map_err(show)?;
    let mut literal = vec![22, 0x0f];
    literal.extend_from_slice(ECHO);
    assert_eq!(offer, literal);
    let output = preview.render(echo(ECHO)?, limits()).map_err(show)?;
    assert_eq!(output.frames().len(), 33);
    assert_eq!(
        output.total_bytes(),
        output.frames().iter().map(Vec::len).sum()
    );
    let manifest = CandidateCoreProfile::new().map_err(show)?;
    let mut entries = 0;
    let mut empty = 0;
    for (index, frame) in output.frames().iter().enumerate() {
        let decoded = decode_candidate_clientbound_configuration_frame(
            frame,
            limits().frame,
            limits().simple,
            limits().nested,
        )
        .map_err(show)?
        .ok_or("missing frame")?;
        assert_eq!(decoded.consumed, frame.len());
        match decoded.payload {
            CandidateConfigurationPayload::Nested(ClientboundNested::RegistryData {
                registry,
                entries: list,
            }) => {
                assert!(index < 32);
                assert_eq!(registry, manifest.registries()[index].registry);
                assert_eq!(list.len(), manifest.registries()[index].entries.len());
                entries += list.len();
                empty += usize::from(list.is_empty());
                for (entry, name) in list.iter().zip(manifest.registries()[index].entries) {
                    let entry = entry.map_err(show)?;
                    assert_eq!(entry.name, *name);
                    assert!(entry.value.is_none());
                }
            }
            CandidateConfigurationPayload::Nested(ClientboundNested::Tags(groups)) => {
                assert_eq!(index, 32);
                assert_eq!(groups.len(), 7);
                assert!(frame.ends_with(&[2, 0xce, 2, 0xd9, 5])); // Parent member-list literal 02ce02d905.
                let mut seen = Vec::new();
                for group in groups.iter() {
                    let group = group.map_err(show)?;
                    for tag in group.tags.iter() {
                        let tag = tag.map_err(show)?;
                        seen.push((
                            group.registry,
                            tag.name,
                            tag.entries
                                .iter()
                                .collect::<Result<Vec<_>, _>>()
                                .map_err(show)?,
                        ));
                    }
                }
                assert_eq!(seen.len(), 55);
                let find = |registry: &str, name: &str| -> Result<&Vec<i32>, String> {
                    let matches: Vec<_> = seen
                        .iter()
                        .filter(|(r, n, _)| *r == registry && *n == name)
                        .collect();
                    if matches.len() != 1 {
                        return Err(format!("missing/duplicate {registry}/{name}"));
                    }
                    Ok(&matches[0].2)
                };
                assert_eq!(
                    find("minecraft:timeline", "minecraft:in_overworld")?,
                    &[0, 1, 2, 3]
                );
                assert_eq!(find("minecraft:timeline", "minecraft:universal")?, &[3]);
                assert_eq!(
                    find("minecraft:block", "minecraft:infiniburn_overworld")?,
                    &[334, 729]
                );
                // Regression for the actual finish_configuration failure. These
                // IDs are scoped to the previously transmitted damage registry.
                let fire = find("minecraft:damage_type", "minecraft:is_fire")?;
                assert_eq!(fire, &[0, 1, 3, 4, 5]);
                let damage = manifest
                    .registries()
                    .iter()
                    .find(|r| r.registry == "minecraft:damage_type")
                    .ok_or("damage registry")?;
                let names: Vec<_> = fire.iter().map(|id| damage.entries[*id as usize]).collect();
                assert_eq!(
                    names,
                    [
                        "minecraft:in_fire",
                        "minecraft:campfire",
                        "minecraft:on_fire",
                        "minecraft:lava",
                        "minecraft:hot_floor"
                    ]
                );
                assert_eq!(
                    find("minecraft:damage_type", "minecraft:bypasses_shield")?,
                    &(0..25).collect::<Vec<_>>()
                );
                assert!(find("minecraft:damage_type", "minecraft:is_explosion")?.is_empty());
                let spear = manifest
                    .id("minecraft:damage_type", "minecraft:spear")
                    .map_err(show)?
                    .wire_id();
                assert!(
                    !find("minecraft:damage_type", "minecraft:bypasses_shield")?.contains(&spear)
                );
                assert_eq!(
                    find("minecraft:block", "minecraft:causes_suffocation")?,
                    &[334, 729]
                );
                assert_eq!(
                    find("minecraft:block", "minecraft:mineable/pickaxe")?,
                    &[334, 729, 1, 12]
                );
                assert_eq!(
                    find("minecraft:block", "minecraft:mineable/axe")?,
                    &[13, 51, 250]
                );
                assert_eq!(
                    find("minecraft:block", "minecraft:mineable/shovel")?,
                    &[8, 9]
                );
                // Finite observed eager-reference key set, independently stated
                // here rather than consuming the production plan constants.
                for (registry, names) in [
                    (
                        "minecraft:banner_pattern",
                        &[
                            "pattern_item/bordure_indented",
                            "pattern_item/creeper",
                            "pattern_item/field_masoned",
                            "pattern_item/flow",
                            "pattern_item/flower",
                            "pattern_item/globe",
                            "pattern_item/guster",
                            "pattern_item/mojang",
                            "pattern_item/piglin",
                            "pattern_item/skull",
                        ][..],
                    ),
                    (
                        "minecraft:block",
                        &[
                            "incorrect_for_copper_tool",
                            "incorrect_for_diamond_tool",
                            "incorrect_for_gold_tool",
                            "incorrect_for_iron_tool",
                            "incorrect_for_netherite_tool",
                            "incorrect_for_stone_tool",
                            "incorrect_for_wooden_tool",
                            "mineable/hoe",
                            "sword_efficient",
                            "sword_instantly_mines",
                            "air",
                            "turns_into_dirt_path",
                            "turns_into_farmland",
                        ][..],
                    ),
                    (
                        "minecraft:entity_type",
                        &[
                            "can_equip_harness",
                            "can_equip_saddle",
                            "can_wear_horse_armor",
                            "can_wear_nautilus_armor",
                        ][..],
                    ),
                    (
                        "minecraft:item",
                        &[
                            "copper_tool_materials",
                            "diamond_tool_materials",
                            "gold_tool_materials",
                            "iron_tool_materials",
                            "netherite_tool_materials",
                            "repairs_chain_armor",
                            "repairs_copper_armor",
                            "repairs_diamond_armor",
                            "repairs_gold_armor",
                            "repairs_iron_armor",
                            "repairs_leather_armor",
                            "repairs_netherite_armor",
                            "repairs_turtle_helmet",
                            "repairs_wolf_armor",
                            "stone_tool_materials",
                            "wooden_tool_materials",
                        ][..],
                    ),
                ] {
                    for name in names {
                        assert!(find(registry, &format!("minecraft:{name}"))?.is_empty());
                    }
                }
                for name in [
                    "minecraft:spawns_cold_variant_farm_animals",
                    "minecraft:spawns_warm_variant_farm_animals",
                ] {
                    assert!(find("minecraft:worldgen/biome", name)?.is_empty());
                }
                // Empty banner definitions have no IDs outside their actual
                // empty transmitted registry. No invented untransmitted holder.
                assert!(
                    manifest
                        .registries()
                        .iter()
                        .find(|r| r.registry == "minecraft:banner_pattern")
                        .ok_or("banner registry")?
                        .entries
                        .is_empty()
                );
            }
            other => return Err(format!("unapproved packet {other:?}")),
        }
        let raw = decode_uncompressed(frame, limits().frame)
            .map_err(show)?
            .ok_or("raw frame")?;
        assert!(matches!(raw.id, 7 | 0x0e)); // Never Finish, feature, custom packet or activation.
    }
    assert_eq!(entries, 108);
    assert_eq!(empty, 9);
    Ok(())
}

#[test]
fn mismatched_empty_duplicate_extra_and_wrong_tuple_echoes_emit_no_fallback() -> Result<(), String>
{
    let preview = CoreProfilePreview::new().map_err(show)?;
    let mut duplicate = vec![2];
    duplicate.extend_from_slice(&ECHO[1..]);
    duplicate.extend_from_slice(&ECHO[1..]);
    for bytes in [
        &b"\x00"[..],
        &b"\x01\x09minecraft\x04core\x0426.2"[..],
        &b"\x01\x09minecraft\x04more\x0426.3"[..],
        &b"\x01\x09othername\x04core\x0426.3"[..],
        &duplicate[..],
    ] {
        assert_eq!(
            preview.render(echo(bytes)?, limits()).err(),
            Some(CorePreviewError::PackMismatch)
        );
    }
    // Immutable failed previews do not poison a later exact caller input.
    assert_eq!(
        preview
            .render(echo(ECHO)?, limits())
            .map_err(show)?
            .frames()
            .len(),
        33
    );
    assert_eq!(
        preview.offer(limits()).map_err(show)?.as_slice(),
        [&[22, 0x0f][..], ECHO].concat()
    );
    Ok(())
}

#[test]
fn exact_aggregate_frame_caps_and_current_nested_quotas_refuse_complete_artifact()
-> Result<(), String> {
    let preview = CoreProfilePreview::new().map_err(show)?;
    let output = preview.render(echo(ECHO)?, limits()).map_err(show)?;
    let exact = CorePreviewLimits {
        maximum_output_bytes: output.total_bytes(),
        ..limits()
    };
    assert_eq!(
        preview
            .render(echo(ECHO)?, exact)
            .map_err(show)?
            .total_bytes(),
        output.total_bytes()
    );
    assert_eq!(
        preview
            .render(
                echo(ECHO)?,
                CorePreviewLimits {
                    maximum_output_bytes: output.total_bytes() - 1,
                    ..limits()
                }
            )
            .err(),
        Some(CorePreviewError::OutputLimit)
    );
    assert_eq!(
        preview
            .render(
                echo(ECHO)?,
                CorePreviewLimits {
                    maximum_frames: 32,
                    ..limits()
                }
            )
            .err(),
        Some(CorePreviewError::FrameLimit)
    );
    let mut small = limits();
    small.nested.maximum_entries = 24;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Nested(_))
    ));
    let mut small = limits();
    small.nested.maximum_text_bytes = 1;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Nested(_))
    ));
    let mut small = limits();
    small.nested.maximum_work_units = 0;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Nested(_))
    ));
    let mut small = limits();
    small.frame.maximum_body_bytes = 1;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Wire(_))
    ));
    let mut small = limits();
    small.frame.maximum_length_prefix_bytes = 1;
    assert!(matches!(
        preview.render(echo(ECHO)?, small),
        Err(CorePreviewError::Wire(_))
    ));
    assert_eq!(output.frames().len(), 33); // Existing complete artifact is immutable.
    Ok(())
}

#[test]
fn borrowed_echo_cannot_bypass_current_simple_limits_or_hard_preview_policy() -> Result<(), String>
{
    let preview = CoreProfilePreview::new().map_err(show)?;
    let borrowed = echo(ECHO)?;
    let mut small = limits();
    small.simple.maximum_list_entries = 0;
    assert!(matches!(
        preview.render(borrowed, small),
        Err(CorePreviewError::Simple(_))
    ));
    let mut small = limits();
    small.simple.maximum_payload_bytes = 20;
    assert!(matches!(
        preview.render(borrowed, small),
        Err(CorePreviewError::Simple(_))
    ));
    for policy in [
        CorePreviewLimits {
            maximum_output_bytes: MAXIMUM_PREVIEW_BYTES + 1,
            ..limits()
        },
        CorePreviewLimits {
            maximum_frames: PREVIEW_FRAMES + 1,
            ..limits()
        },
        CorePreviewLimits {
            frame: FrameLimits {
                maximum_body_bytes: MAXIMUM_PREVIEW_BYTES + 1,
                ..limits().frame
            },
            ..limits()
        },
        CorePreviewLimits {
            frame: FrameLimits {
                maximum_length_prefix_bytes: 0,
                ..limits().frame
            },
            ..limits()
        },
    ] {
        assert_eq!(
            preview.render(borrowed, policy).err(),
            Some(CorePreviewError::InvalidLimits)
        );
        assert_eq!(
            preview.offer(policy).err(),
            Some(CorePreviewError::InvalidLimits)
        );
    }
    assert_eq!(
        preview
            .offer(CorePreviewLimits {
                maximum_output_bytes: 22,
                ..limits()
            })
            .err(),
        Some(CorePreviewError::OutputLimit)
    );
    assert_eq!(
        preview
            .offer(CorePreviewLimits {
                maximum_output_bytes: 23,
                ..limits()
            })
            .map_err(show)?
            .len(),
        23
    );
    Ok(())
}

// Independently stated finite requirements from component field references and
// their named data resources; not read from the production profile manifest.
const COMPONENT_HOLDERS: &[(&str, &[&str])] = &[
    (
        "trim_material",
        &[
            "amethyst",
            "copper",
            "diamond",
            "emerald",
            "gold",
            "iron",
            "lapis",
            "netherite",
            "quartz",
            "redstone",
            "resin",
        ],
    ),
    (
        "jukebox_song",
        &[
            "11",
            "13",
            "5",
            "blocks",
            "bounce",
            "cat",
            "chirp",
            "creator",
            "creator_music_box",
            "far",
            "lava_chicken",
            "mall",
            "mellohi",
            "otherside",
            "pigstep",
            "precipice",
            "relic",
            "stal",
            "strad",
            "tears",
            "wait",
            "ward",
        ],
    ),
    (
        "decorated_pot_pattern",
        &[
            "angler",
            "archer",
            "arms_up",
            "blade",
            "brewer",
            "burn",
            "danger",
            "explorer",
            "flow",
            "friend",
            "guster",
            "heart",
            "heartbreak",
            "howl",
            "miner",
            "mourner",
            "plenty",
            "prize",
            "scrape",
            "sheaf",
            "shelter",
            "skull",
            "snort",
        ],
    ),
    ("instrument", &["ponder_goat_horn"]),
    ("block_transformer", &["axe", "hoe", "shovel"]),
    ("chicken_variant", &["temperate", "cold", "warm"]),
    ("damage_type", &["spear"]),
];

#[test]
fn eager_item_holders_including_redstone_are_in_actual_omitted_registry_frames()
-> Result<(), String> {
    use std::collections::BTreeMap;
    let preview = CoreProfilePreview::new().map_err(show)?;
    let output = preview.render(echo(ECHO)?, limits()).map_err(show)?;
    let mut registries = BTreeMap::new();
    for frame in &output.frames()[..32] {
        let frame = decode_uncompressed(frame, limits().frame)
            .map_err(show)?
            .ok_or("frame")?;
        let decoded = ironleaf_java::configuration_nested::decode_clientbound(
            frame.id,
            frame.payload,
            limits().nested,
        )
        .map_err(show)?;
        let ClientboundNested::RegistryData { registry, entries } = decoded else {
            return Err("registry frame expected".into());
        };
        let mut names = Vec::new();
        for entry in entries.iter() {
            let entry = entry.map_err(show)?;
            assert!(entry.value.is_none()); // Exact known-pack cache, no invented NBT.
            names.push(entry.name.to_owned());
        }
        assert!(registries.insert(registry.to_owned(), names).is_none());
    }
    assert!(
        registries
            .get("minecraft:trim_material")
            .ok_or("trim material")?
            .iter()
            .any(|n| n == "minecraft:redstone"),
        "real client missing-element regression"
    );
    let mut requirements = 0;
    for (family, names) in COMPONENT_HOLDERS {
        let registry = format!("minecraft:{family}");
        let emitted = registries
            .get(&registry)
            .ok_or_else(|| format!("missing {registry}"))?;
        for name in *names {
            let key = format!("minecraft:{name}");
            assert_eq!(
                emitted.iter().filter(|n| **n == key).count(),
                1,
                "required holder {registry}/{key}"
            );
            requirements += 1;
        }
        if *family != "damage_type" {
            assert_eq!(emitted.len(), names.len());
        }
    }
    assert_eq!(requirements, 64); // Temperate was present; 63 additional holders.
    assert_eq!(
        registries
            .get("minecraft:trim_pattern")
            .ok_or("trim pattern")?
            .len(),
        0
    );
    Ok(())
}

#[test]
fn removal_of_any_observed_component_holder_refuses_the_fixed_manifest() -> Result<(), String> {
    use ironleaf_java::core_profile::{CoreProfileError, validate_manifest};
    let p = CandidateCoreProfile::new().map_err(show)?;
    for (family, names) in COMPONENT_HOLDERS {
        let registry = format!("minecraft:{family}");
        let index = p
            .registries()
            .iter()
            .position(|r| r.registry == registry)
            .ok_or("registry")?;
        for name in *names {
            let key = format!("minecraft:{name}");
            let mut members = p.registries()[index].entries.to_vec();
            let entry = members
                .iter()
                .position(|m| *m == key)
                .ok_or("required member")?;
            members.remove(entry);
            let mut candidate = p.registries().to_vec();
            candidate[index].entries = &members;
            assert_eq!(
                validate_manifest(&candidate, p.timeline_tags(), p.dependencies()),
                Err(CoreProfileError::MissingEntry),
                "unbound holder {registry}/{key}"
            );
        }
    }
    Ok(())
}
