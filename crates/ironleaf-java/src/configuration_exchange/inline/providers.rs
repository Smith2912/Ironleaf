use super::*;

pub(super) fn uniform(min: i32, max: i32) -> Tag {
    Compound(vec![
        ("type", id("uniform")),
        ("min_inclusive", Int(min)),
        ("max_inclusive", Int(max)),
    ])
}

fn by_tag(tag: &str) -> Tag {
    Compound(vec![("type", id("matching_block_tag")), ("tag", id(tag))])
}
fn block(block: &str) -> Tag {
    Compound(vec![("type", id("matching_blocks")), ("blocks", id(block))])
}
fn rules(entries: Vec<Tag>) -> Tag {
    Compound(vec![("type", id("rule_based")), ("rules", List(entries))])
}
fn rule(predicate: Tag, result: Tag) -> Tag {
    Compound(vec![("if_true", predicate), ("then", result)])
}
fn state(name: &str) -> Tag {
    Compound(vec![("id", id(name))])
}

pub(super) fn provider(name: &str) -> Result<Tag, ExchangeError> {
    let age = |source, min, max| {
        Compound(vec![
            ("type", id("randomized_int")),
            ("source", source),
            ("property", string("age")),
            ("values", uniform(min, max)),
        ])
    };
    let noise = |octave| {
        Compound(vec![
            ("base_octave", Int(octave)),
            ("base_amplitude", Double(0.955388882960065)),
        ])
    };
    let states = |names: &str| List(names.split_whitespace().map(id).collect());
    Ok(match name {
        "mangrove_propagule" => age(
            Compound(vec![
                ("id", id(name)),
                (
                    "properties",
                    Compound(vec![
                        ("hanging", string("true")),
                        ("age", string("0")),
                        ("stage", string("0")),
                        ("waterlogged", string("false")),
                    ]),
                ),
            ]),
            0,
            4,
        ),
        "cave_vines_head" | "cave_vines_body" => {
            let head = name.ends_with("head");
            let plant = if head {
                "cave_vines"
            } else {
                "cave_vines_plant"
            };
            let mut props = vec![("berries", string("true"))];
            if head {
                props.push(("age", string("0")));
            }
            let berries = Compound(vec![("id", id(plant)), ("properties", Compound(props))]);
            let weighted = Compound(vec![
                ("type", id("weighted")),
                (
                    "entries",
                    List(vec![
                        Compound(vec![("data", id(plant)), ("weight", Int(4))]),
                        Compound(vec![("data", berries), ("weight", Int(1))]),
                    ]),
                ),
            ]);
            if head {
                age(weighted, 23, 25)
            } else {
                weighted
            }
        }
        "flower_flower_forest" => Compound(vec![
            ("type", id("noise")),
            ("seed", Long(2345)),
            ("noise", noise(0)),
            ("scale", Float(1.0 / 48.0)),
            (
                "states",
                states(
                    "dandelion poppy allium azure_bluet red_tulip orange_tulip white_tulip pink_tulip oxeye_daisy cornflower lily_of_the_valley",
                ),
            ),
        ]),
        "flower_meadow" => Compound(vec![
            ("type", id("dual_noise")),
            ("seed", Long(2345)),
            ("noise", noise(-3)),
            ("scale", Float(1.0)),
            ("slow_noise", noise(-10)),
            ("slow_scale", Float(1.0)),
            ("variety", List(vec![Int(1), Int(3)])),
            (
                "states",
                states(
                    "tall_grass allium poppy azure_bluet dandelion cornflower oxeye_daisy short_grass",
                ),
            ),
        ]),
        "flower_plain" => Compound(vec![
            ("type", id("noise_threshold")),
            ("seed", Long(2345)),
            ("noise", noise(0)),
            ("scale", Float(0.005)),
            ("default_state", id("dandelion")),
            ("high_chance", Float(1.0 / 3.0)),
            ("threshold", Float(-0.8)),
            (
                "high_states",
                states("poppy azure_bluet oxeye_daisy cornflower"),
            ),
            (
                "low_states",
                states("orange_tulip red_tulip pink_tulip white_tulip"),
            ),
        ]),
        "podzol_beneath_tree" => rules(vec![rule(
            by_tag("beneath_tree_podzol_replaceable"),
            state("podzol"),
        )]),
        "soil_beneath_tree" => rules(vec![rule(
            Compound(vec![
                ("type", id("not")),
                ("predicate", by_tag("cannot_replace_below_tree_trunk")),
            ]),
            state("dirt"),
        )]),
        _ => return Err(ExchangeError::MissingRegistryValue),
    })
}

fn copy_rule(from: &str, to: &str) -> Tag {
    rule(
        block(from),
        Compound(vec![("type", id("copy_properties")), ("source", state(to))]),
    )
}

fn axe() -> Tag {
    let mut stripping = vec![];
    for wood in [
        "oak", "dark_oak", "pale_oak", "poplar", "acacia", "cherry", "birch", "jungle", "spruce",
        "warped", "crimson", "mangrove", "bamboo",
    ] {
        let parts: &[&str] = match wood {
            "warped" | "crimson" => &["stem", "hyphae"],
            "bamboo" => &["block"],
            _ => &["wood", "log"],
        };
        for part in parts {
            let from = format!("{wood}_{part}");
            stripping.push(copy_rule(&from, &format!("stripped_{from}")));
        }
    }
    let mut actions = vec![Compound(vec![
        ("sound", id("item.axe.strip")),
        ("item_damage_per_use", Int(1)),
        ("block_state_provider", rules(stripping)),
    ])];
    let ordinary: &[&str] = &[
        "copper",
        "cut_copper",
        "chiseled_copper",
        "cut_copper_slab",
        "cut_copper_stairs",
        "copper_trapdoor",
        "copper_bars",
        "copper_grate",
        "copper_bulb",
        "copper_lantern",
        "copper_golem_statue",
        "lightning_rod",
        "copper_chain",
    ];
    for wax in [false, true] {
        let action = if wax { "wax_off" } else { "scrape" };
        for group in [ordinary, &["copper_chest"], &["copper_door"]] {
            let mut changes = vec![];
            for &kind in group {
                let mut previous = None;
                for stage in ["", "exposed_", "weathered_", "oxidized_"] {
                    let current = if stage.is_empty() && kind == "copper" {
                        "copper_block".to_owned()
                    } else {
                        format!("{stage}{kind}")
                    };
                    if wax {
                        changes.push(copy_rule(&format!("waxed_{current}"), &current));
                    } else if let Some(old) = previous.as_deref() {
                        changes.push(copy_rule(&current, old));
                    }
                    previous = Some(current);
                }
            }
            let mut fields = vec![
                ("sound", id(&format!("item.axe.{action}"))),
                ("particle", id(action)),
                ("item_damage_per_use", Int(1)),
                ("block_state_provider", rules(changes)),
            ];
            if group.len() == 1 {
                fields.push(("update_from_neighbors", Byte(false)));
            }
            if group == ["copper_chest"] {
                fields.push(("transform_type", string("copper_chest")));
            }
            actions.push(Compound(fields));
        }
    }
    List(actions)
}

pub(super) fn transformer(name: &str) -> Tag {
    if name == "axe" {
        return axe();
    }
    let till = name == "hoe";
    let sound = if till {
        "item.hoe.till"
    } else {
        "item.shovel.flatten"
    };
    let clear_above = |predicate| {
        Compound(vec![
            ("type", id("all_of")),
            (
                "predicates",
                List(vec![
                    predicate,
                    Compound(vec![
                        ("type", id("matching_block_tag")),
                        ("tag", id("air")),
                        ("offset", List(vec![Int(0), Int(1), Int(0)])),
                    ]),
                ]),
            ),
        ])
    };
    let changes = if till {
        vec![
            rule(
                clear_above(by_tag("turns_into_farmland")),
                state("farmland"),
            ),
            rule(clear_above(block("coarse_dirt")), state("dirt")),
        ]
    } else {
        vec![rule(
            clear_above(by_tag("turns_into_dirt_path")),
            state("dirt_path"),
        )]
    };
    let mut actions = vec![Compound(vec![
        ("sound", id(sound)),
        ("disallowed_faces", List(vec![string("down")])),
        ("item_damage_per_use", Int(1)),
        ("block_state_provider", rules(changes)),
    ])];
    if till {
        actions.push(Compound(vec![
            ("sound", id(sound)),
            ("drop_strategy", string("clicked_face")),
            ("loot", id("till/rooted_dirt")),
            ("item_damage_per_use", Int(1)),
            (
                "block_state_provider",
                rules(vec![rule(block("rooted_dirt"), state("dirt"))]),
            ),
        ]));
    }
    List(actions)
}
