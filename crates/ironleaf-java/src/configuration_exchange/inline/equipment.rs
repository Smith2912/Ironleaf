use super::*;

pub(super) fn damage(name: &str) -> Tag {
    let message = match name {
        "bad_respawn_point" => "badRespawnPoint",
        "in_fire" | "campfire" => "inFire",
        "dragon_breath" => "dragonBreath",
        "dry_out" => "dryout",
        "ender_pearl" => "fall",
        "falling_anvil" => "anvil",
        "falling_block" => "fallingBlock",
        "falling_stalactite" => "fallingStalactite",
        "fly_into_wall" => "flyIntoWall",
        "generic_kill" => "genericKill",
        "hot_floor" => "hotFloor",
        "in_wall" => "inWall",
        "indirect_magic" => "indirectMagic",
        "lightning_bolt" => "lightningBolt",
        "mob_attack" | "mob_attack_no_aggro" | "mob_projectile" | "spit" | "wind_charge" => "mob",
        "on_fire" | "unattributed_fireball" => "onFire",
        "out_of_world" => "outOfWorld",
        "outside_border" => "outsideBorder",
        "player_attack" => "player",
        "player_explosion" => "explosion.player",
        "sulfur_cube_hot" => "sulfurCubeHot",
        "sweet_berry_bush" => "sweetBerryBush",
        "wither_skull" => "witherSkull",
        _ => name,
    };
    let exhaustion = match name {
        "cramming" | "generic" | "magic" | "stalagmite" | "starve" | "wither" | "dragon_breath"
        | "drown" | "ender_pearl" | "fall" | "fly_into_wall" | "freeze" | "generic_kill"
        | "in_wall" | "indirect_magic" | "on_fire" | "out_of_world" | "outside_border"
        | "sonic_boom" => 0.0,
        _ => 0.1,
    };
    let scaling = match name {
        "bad_respawn_point" | "explosion" | "player_explosion" | "sonic_boom" => "always",
        _ => "when_caused_by_living_non_player",
    };
    let effect = match name {
        "campfire"
        | "in_fire"
        | "fireball"
        | "lava"
        | "hot_floor"
        | "on_fire"
        | "sulfur_cube_hot"
        | "unattributed_fireball" => "burning",
        "drown" => "drowning",
        "freeze" => "freezing",
        "sweet_berry_bush" => "poking",
        "thorns" => "thorns",
        _ => "hurt",
    };
    let death = match name {
        "fall" | "ender_pearl" => "fall_variants",
        "bad_respawn_point" => "intentional_game_design",
        _ => "default",
    };
    Compound(vec![
        ("message_id", string(message)),
        ("scaling", string(scaling)),
        ("exhaustion", Float(exhaustion)),
        ("effects", string(effect)),
        ("death_message_type", string(death)),
    ])
}

pub(super) fn enchantment(name: &str) -> Result<Tag, ExchangeError> {
    // Max level, table weight, minimum/maximum base cost, cost step,
    // supported item tag, slot group, exclusive set (if any).
    let (level, weight, min, max, step, items, slot, exclusive) = match name {
        "aqua_affinity" => (1, 2, 1, 41, 0, "head_armor", "head", ""),
        "bane_of_arthropods" | "smite" => (5, 5, 5, 25, 8, "weapon", "mainhand", "damage"),
        "binding_curse" => (1, 1, 25, 50, 0, "equippable", "armor", ""),
        "blast_protection" => (4, 2, 5, 13, 8, "armor", "armor", "armor"),
        "breach" => (4, 2, 15, 65, 9, "mace", "mainhand", "damage"),
        "channeling" => (1, 1, 25, 50, 0, "trident", "mainhand", ""),
        "density" => (5, 5, 5, 25, 8, "mace", "mainhand", "damage"),
        "depth_strider" => (3, 2, 10, 25, 10, "foot_armor", "feet", "boots"),
        "efficiency" => (5, 10, 1, 51, 10, "mining", "mainhand", ""),
        "feather_falling" => (4, 5, 5, 11, 6, "foot_armor", "armor", ""),
        "fire_aspect" => (2, 2, 10, 60, 20, "fire_aspect", "mainhand", ""),
        "fire_protection" => (4, 5, 10, 18, 8, "armor", "armor", "armor"),
        "flame" => (1, 2, 20, 50, 0, "bow", "mainhand", ""),
        "fortune" => (3, 2, 15, 65, 9, "mining_loot", "mainhand", "mining"),
        "frost_walker" => (2, 2, 10, 25, 10, "foot_armor", "feet", "boots"),
        "impaling" => (5, 2, 1, 21, 8, "trident", "mainhand", "damage"),
        "infinity" => (1, 1, 20, 50, 0, "bow", "mainhand", "bow"),
        "knockback" => (2, 5, 5, 55, 20, "melee_weapon", "mainhand", ""),
        "looting" => (3, 2, 15, 65, 9, "melee_weapon", "mainhand", ""),
        "loyalty" => (3, 5, 12, 50, 7, "trident", "mainhand", ""),
        "luck_of_the_sea" | "lure" => (3, 2, 15, 65, 9, "fishing", "mainhand", ""),
        "lunge" => (3, 5, 5, 25, 8, "lunge", "hand", ""),
        "mending" => (1, 2, 25, 75, 25, "durability", "any", ""),
        "multishot" => (1, 2, 20, 50, 0, "crossbow", "mainhand", "crossbow"),
        "piercing" => (4, 10, 1, 50, 10, "crossbow", "mainhand", "crossbow"),
        "power" => (5, 10, 1, 16, 10, "bow", "mainhand", ""),
        "projectile_protection" => (4, 5, 3, 9, 6, "armor", "armor", "armor"),
        "protection" => (4, 10, 1, 12, 11, "armor", "armor", "armor"),
        "punch" => (2, 2, 12, 37, 20, "bow", "mainhand", ""),
        "quick_charge" => (3, 5, 12, 50, 20, "crossbow", "mainhand", ""),
        "respiration" => (3, 2, 10, 40, 10, "head_armor", "head", ""),
        "riptide" => (3, 2, 17, 50, 7, "trident", "hand", "riptide"),
        "sharpness" => (5, 10, 1, 21, 11, "sharp_weapon", "mainhand", "damage"),
        "silk_touch" => (1, 1, 15, 65, 0, "mining_loot", "mainhand", "mining"),
        "soul_speed" => (3, 1, 10, 25, 10, "foot_armor", "feet", ""),
        "sweeping_edge" => (3, 2, 5, 20, 9, "sweeping", "mainhand", ""),
        "swift_sneak" => (3, 1, 25, 75, 25, "leg_armor", "legs", ""),
        "thorns" => (3, 1, 10, 60, 20, "armor", "any", ""),
        "unbreaking" => (3, 5, 5, 55, 8, "durability", "any", ""),
        "vanishing_curse" => (1, 1, 25, 50, 0, "vanishing", "any", ""),
        "wind_burst" => (3, 2, 15, 65, 9, "mace", "mainhand", ""),
        _ => return Err(ExchangeError::MissingRegistryValue),
    };
    let cost = |base, delta| {
        Compound(vec![
            ("base", Int(base)),
            ("per_level_above_first", Int(delta)),
        ])
    };
    let mut slots = vec![string(slot)];
    if name == "quick_charge" {
        slots.push(string("offhand"));
    }
    let mut fields = vec![
        (
            "description",
            translate(format!("enchantment.minecraft.{name}")),
        ),
        (
            "supported_items",
            Text(format!("#minecraft:enchantable/{items}")),
        ),
        ("weight", Int(weight)),
        ("max_level", Int(level)),
        ("min_cost", cost(min, step)),
        ("max_cost", cost(max, if max == 50 { 0 } else { step })),
        (
            "anvil_cost",
            Int(match weight {
                1 => 8,
                2 => 4,
                5 => 2,
                _ => 1,
            }),
        ),
        ("slots", List(slots)),
        ("effects", effects(name)),
    ];
    if !exclusive.is_empty() {
        fields.push((
            "exclusive_set",
            Text(format!("#minecraft:exclusive_set/{exclusive}")),
        ));
    }
    match name {
        "thorns" => fields.push((
            "primary_items",
            string("#minecraft:enchantable/chest_armor"),
        )),
        "sharpness" | "smite" | "bane_of_arthropods" | "fire_aspect" => fields.push((
            "primary_items",
            string("#minecraft:enchantable/melee_weapon"),
        )),
        _ => {}
    }
    Ok(Compound(fields))
}

fn effects(name: &str) -> Tag {
    fn linear(base: f32, delta: f32) -> Tag {
        Compound(vec![
            ("type", id("linear")),
            ("base", Float(base)),
            ("per_level_above_first", Float(delta)),
        ])
    }
    let mut fields = vec![];
    let modifier = match name {
        "aqua_affinity" => Some((
            "submerged_mining_speed",
            "add_multiplied_total",
            linear(4.0, 4.0),
        )),
        "blast_protection" => Some((
            "explosion_knockback_resistance",
            "add_value",
            linear(0.15, 0.15),
        )),
        "depth_strider" => Some((
            "water_movement_efficiency",
            "add_value",
            linear(1.0 / 3.0, 1.0 / 3.0),
        )),
        "efficiency" => Some((
            "mining_efficiency",
            "add_value",
            Compound(vec![("type", id("levels_squared")), ("added", Float(1.0))]),
        )),
        "fire_protection" => Some(("burning_time", "add_multiplied_base", linear(-0.15, -0.15))),
        "respiration" => Some(("oxygen_bonus", "add_value", linear(1.0, 1.0))),
        "sweeping_edge" => Some((
            "sweeping_damage_ratio",
            "add_value",
            Compound(vec![
                ("type", id("fraction")),
                ("numerator", linear(1.0, 1.0)),
                ("denominator", linear(2.0, 1.0)),
            ]),
        )),
        "swift_sneak" => Some(("sneaking_speed", "add_value", linear(0.15, 0.15))),
        _ => None,
    };
    if let Some((attribute, operation, amount)) = modifier {
        fields.push((
            "minecraft:attributes",
            List(vec![Compound(vec![
                ("attribute", id(attribute)),
                ("id", id(&format!("enchantment.{name}"))),
                ("operation", string(operation)),
                ("amount", amount),
            ])]),
        ));
    }
    let add = |a, b| Compound(vec![("type", id("add")), ("value", linear(a, b))]);
    let increment = |amount| single(add(amount, amount));
    let zero = || Compound(vec![("type", id("set")), ("value", Float(0.0))]);
    let direct = || {
        condition(
            "damage_source_properties",
            Compound(vec![("is_direct", Byte(true))]),
        )
    };
    let arrows = || entity_type("direct_attacker", "#minecraft:arrows");
    match name {
        "binding_curse" => fields.push(("minecraft:prevent_armor_change", Compound(vec![]))),
        "vanishing_curse" => fields.push(("minecraft:prevent_equipment_drop", Compound(vec![]))),
        "breach" => fields.push(("minecraft:armor_effectiveness", increment(-0.15))),
        "density" => fields.push(("minecraft:smash_damage_per_fallen_block", increment(0.5))),
        "knockback" => fields.push(("minecraft:knockback", increment(1.0))),
        "loyalty" => fields.push(("minecraft:trident_return_acceleration", increment(1.0))),
        "luck_of_the_sea" => fields.push(("minecraft:fishing_luck_bonus", increment(1.0))),
        "lure" => fields.push(("minecraft:fishing_time_reduction", increment(5.0))),
        "multishot" => fields.extend([
            ("minecraft:projectile_count", increment(2.0)),
            ("minecraft:projectile_spread", increment(10.0)),
        ]),
        "piercing" => fields.push(("minecraft:projectile_piercing", increment(1.0))),
        "sharpness" => fields.push(("minecraft:damage", single(add(1.0, 0.5)))),
        "power" => fields.push(("minecraft:damage", conditional(add(1.0, 0.5), arrows()))),
        "punch" => fields.push(("minecraft:knockback", conditional(add(1.0, 1.0), arrows()))),
        "silk_touch" => fields.push(("minecraft:block_experience", single(zero()))),
        "mending" => fields.push((
            "minecraft:repair_with_xp",
            single(Compound(vec![
                ("type", id("multiply")),
                ("factor", Float(2.0)),
            ])),
        )),
        "infinity" => fields.push((
            "minecraft:ammo_use",
            conditional(zero(), tool("minecraft:arrow")),
        )),
        "flame" => fields.push((
            "minecraft:projectile_spawned",
            single(Compound(vec![
                ("type", id("ignite")),
                ("duration", Float(100.0)),
            ])),
        )),
        "fire_aspect" => fields.push((
            "minecraft:post_attack",
            attack(
                "attacker",
                "victim",
                Compound(vec![("type", id("ignite")), ("duration", linear(4.0, 4.0))]),
                direct(),
            ),
        )),
        "looting" => fields.push((
            "minecraft:equipment_drops",
            List(vec![Compound(vec![
                ("enchanted", string("attacker")),
                ("effect", add(0.01, 0.01)),
                ("requirements", entity_type("attacker", "minecraft:player")),
            ])]),
        )),
        "quick_charge" => {
            let sounds = (1..=3)
                .map(|level| {
                    Compound(vec![
                        ("start", id(&format!("item.crossbow.quick_charge_{level}"))),
                        ("end", id("item.crossbow.loading_end")),
                    ])
                })
                .collect();
            fields.extend([
                ("minecraft:crossbow_charge_time", add(-0.25, -0.25)),
                ("minecraft:crossbow_charging_sounds", List(sounds)),
            ]);
        }
        "riptide" => fields.extend([
            ("minecraft:trident_spin_attack_strength", add(1.5, 0.75)),
            (
                "minecraft:trident_sound",
                List(
                    (1..=3)
                        .map(|level| id(&format!("item.trident.riptide_{level}")))
                        .collect(),
                ),
            ),
        ]),
        "protection"
        | "fire_protection"
        | "blast_protection"
        | "projectile_protection"
        | "feather_falling"
        | "frost_walker" => {
            let (amount, kind) = match name {
                "fire_protection" => (2.0, "is_fire"),
                "blast_protection" => (2.0, "is_explosion"),
                "projectile_protection" => (2.0, "is_projectile"),
                "feather_falling" => (3.0, "is_fall"),
                "frost_walker" => (0.0, "burn_from_stepping"),
                _ => (1.0, ""),
            };
            let test = |tag: &str, expected| {
                Compound(vec![
                    ("id", Text(format!("#minecraft:{tag}"))),
                    ("expected", Byte(expected)),
                ])
            };
            let mut tags = vec![];
            if !kind.is_empty() {
                tags.push(test(kind, true));
            }
            tags.push(test("bypasses_invulnerability", false));
            let requirement = condition(
                "damage_source_properties",
                Compound(vec![("tags", List(tags))]),
            );
            if name == "frost_walker" {
                fields.push((
                    "minecraft:damage_immunity",
                    conditional(Compound(vec![]), requirement),
                ));
                fields.push(("minecraft:location_changed", freeze_water(linear(3.0, 1.0))));
            } else {
                fields.push((
                    "minecraft:damage_protection",
                    conditional(add(amount, amount), requirement),
                ));
            }
        }
        "smite" | "impaling" | "bane_of_arthropods" => {
            let targets = || entity_type("this", &format!("#minecraft:sensitive_to_{name}"));
            fields.push(("minecraft:damage", conditional(add(2.5, 2.5), targets())));
            if name == "bane_of_arthropods" {
                let slow = Compound(vec![
                    ("type", id("apply_mob_effect")),
                    ("to_apply", id("slowness")),
                    ("min_duration", Float(1.5)),
                    ("max_duration", linear(1.5, 0.5)),
                    ("min_amplifier", Float(3.0)),
                    ("max_amplifier", Float(3.0)),
                ]);
                fields.push((
                    "minecraft:post_attack",
                    attack("attacker", "victim", slow, all(vec![targets(), direct()])),
                ));
            }
        }
        "unbreaking" => {
            let reduce = |a, b, req| {
                let chance = Compound(vec![
                    ("type", id("fraction")),
                    ("numerator", linear(a, a)),
                    ("denominator", linear(b * 2.0, b)),
                ]);
                let effect = Compound(vec![("type", id("remove_binomial")), ("chance", chance)]);
                Compound(vec![("effect", effect), ("requirements", req)])
            };
            let armor = || tool("#minecraft:enchantable/armor");
            fields.push((
                "minecraft:item_damage",
                List(vec![
                    reduce(2.0, 5.0, armor()),
                    reduce(1.0, 1.0, invert(armor())),
                ]),
            ));
        }
        "thorns" => {
            let retaliation = sequence(vec![
                Compound(vec![
                    ("type", id("damage_entity")),
                    ("damage_type", id("thorns")),
                    ("min_damage", Float(1.0)),
                    ("max_damage", Float(5.0)),
                ]),
                wear(2.0),
            ]);
            fields.push((
                "minecraft:post_attack",
                attack(
                    "victim",
                    "attacker",
                    retaliation,
                    chance(linear(0.15, 0.15)),
                ),
            ));
        }
        "channeling" => {
            let storm = || {
                Compound(vec![
                    ("type", id("weather_check")),
                    ("thundering", Byte(true)),
                ])
            };
            let bolt = || {
                sequence(vec![
                    Compound(vec![
                        ("type", id("summon_entity")),
                        ("entity", id("lightning_bolt")),
                    ]),
                    sound(id("item.trident.thunder"), Float(1.0), 5.0),
                ])
            };
            let location = condition(
                "location_check",
                Compound(vec![
                    ("can_see_sky", Byte(true)),
                    (
                        "block",
                        Compound(vec![("blocks", string("#minecraft:lightning_rods"))]),
                    ),
                ]),
            );
            fields.push((
                "minecraft:hit_block",
                conditional(
                    bolt(),
                    all(vec![
                        storm(),
                        entity_type("this", "minecraft:trident"),
                        location,
                    ]),
                ),
            ));
            let sky = entity(
                "this",
                Compound(vec![(
                    "location",
                    Compound(vec![("can_see_sky", Byte(true))]),
                )]),
            );
            fields.push((
                "minecraft:post_attack",
                attack(
                    "attacker",
                    "victim",
                    bolt(),
                    all(vec![
                        storm(),
                        sky,
                        entity_type("direct_attacker", "minecraft:trident"),
                    ]),
                ),
            ));
        }
        "wind_burst" => {
            let strength = Compound(vec![
                ("type", id("lookup")),
                ("fallback", linear(1.5, 0.35)),
                ("values", List(vec![Float(1.2), Float(1.75), Float(2.2)])),
            ]);
            let burst = Compound(vec![
                ("type", id("explode")),
                ("block_interaction", string("trigger")),
                (
                    "immune_blocks",
                    string("#minecraft:blocks_wind_charge_explosions"),
                ),
                ("radius", Float(3.5)),
                ("knockback_multiplier", strength),
                (
                    "small_particle",
                    Compound(vec![("type", id("gust_emitter_small"))]),
                ),
                (
                    "large_particle",
                    Compound(vec![("type", id("gust_emitter_large"))]),
                ),
                ("sound", id("entity.wind_charge.wind_burst")),
            ]);
            let falling = entity(
                "direct_attacker",
                Compound(vec![
                    ("flags", Compound(vec![("is_flying", Byte(false))])),
                    (
                        "movement",
                        Compound(vec![("fall_distance", Compound(vec![("min", Float(1.5))]))]),
                    ),
                ]),
            );
            fields.push((
                "minecraft:post_attack",
                attack("attacker", "attacker", burst, falling),
            ));
        }
        "lunge" => {
            let vector = |x| List(vec![Float(x), Float(0.0), Float(1.0)]);
            let move_forward = Compound(vec![
                ("type", id("apply_impulse")),
                ("coordinate_scale", vector(1.0)),
                ("direction", vector(0.0)),
                ("magnitude", linear(0.458, 0.458)),
            ]);
            let sounds = List(
                (1..=3)
                    .map(|i| id(&format!("item.spear.lunge_{i}")))
                    .collect(),
            );
            let action = sequence(vec![
                wear(1.0),
                Compound(vec![
                    ("type", id("apply_exhaustion")),
                    ("amount", linear(4.0, 4.0)),
                ]),
                move_forward,
                sound(sounds, Float(1.0), 1.0),
            ]);
            let player = |fields| {
                entity(
                    "this",
                    Compound(vec![("minecraft:type_specific/player", Compound(fields))]),
                )
            };
            let fed = player(vec![(
                "food",
                Compound(vec![("level", Compound(vec![("min", Int(7))]))]),
            )]);
            let creative = player(vec![("gamemode", List(vec![string("creative")]))]);
            let req = all(vec![
                unmounted(),
                flag("is_fall_flying", false),
                flag("is_in_water", false),
                any(vec![invert(player(vec![])), creative, fed]),
            ]);
            fields.push(("minecraft:post_piercing_attack", conditional(action, req)));
        }
        "soul_speed" => fields.extend(soul_speed(linear(0.0405, 0.0105))),
        _ => {}
    }
    Compound(fields)
}

fn single(effect: Tag) -> Tag {
    List(vec![Compound(vec![("effect", effect)])])
}
fn conditional(effect: Tag, req: Tag) -> Tag {
    List(vec![Compound(vec![
        ("effect", effect),
        ("requirements", req),
    ])])
}
fn sequence(effects: Vec<Tag>) -> Tag {
    Compound(vec![("type", id("all_of")), ("effects", List(effects))])
}
fn attack(enchanted: &str, affected: &str, effect: Tag, req: Tag) -> Tag {
    List(vec![Compound(vec![
        ("enchanted", string(enchanted)),
        ("affected", string(affected)),
        ("effect", effect),
        ("requirements", req),
    ])])
}
fn all(terms: Vec<Tag>) -> Tag {
    Compound(vec![("type", id("all_of")), ("terms", List(terms))])
}
fn any(terms: Vec<Tag>) -> Tag {
    Compound(vec![("type", id("any_of")), ("terms", List(terms))])
}
fn invert(term: Tag) -> Tag {
    Compound(vec![("type", id("inverted")), ("term", term)])
}
fn condition(kind: &str, predicate: Tag) -> Tag {
    Compound(vec![("type", id(kind)), ("predicate", predicate)])
}
fn tool(items: &str) -> Tag {
    condition("match_tool", Compound(vec![("items", string(items))]))
}
fn entity(target: &str, predicate: Tag) -> Tag {
    Compound(vec![
        ("type", id("entity_properties")),
        ("entity", string(target)),
        ("predicate", predicate),
    ])
}
fn entity_type(target: &str, kind: &str) -> Tag {
    entity(
        target,
        Compound(vec![("minecraft:entity_type", string(kind))]),
    )
}
fn unmounted() -> Tag {
    invert(entity(
        "this",
        Compound(vec![("vehicle", Compound(vec![]))]),
    ))
}
fn flag(key: &'static str, value: bool) -> Tag {
    entity(
        "this",
        Compound(vec![("flags", Compound(vec![(key, Byte(value))]))]),
    )
}
fn wear(amount: f32) -> Tag {
    Compound(vec![
        ("type", id("change_item_damage")),
        ("amount", Float(amount)),
    ])
}
fn chance(amount: Tag) -> Tag {
    Compound(vec![
        ("type", id("random_chance")),
        (
            "chance",
            Compound(vec![("type", id("enchantment_level")), ("amount", amount)]),
        ),
    ])
}
fn sound(event: Tag, pitch: Tag, volume: f32) -> Tag {
    Compound(vec![
        ("type", id("play_sound")),
        ("sound", event),
        ("pitch", pitch),
        ("volume", Float(volume)),
    ])
}

fn freeze_water(radius: Tag) -> Tag {
    let offset = |y| List(vec![Int(0), Int(y), Int(0)]);
    let conditions = vec![
        Compound(vec![
            ("type", id("matching_block_tag")),
            ("offset", offset(1)),
            ("tag", id("air")),
        ]),
        Compound(vec![
            ("type", id("matching_blocks")),
            ("blocks", id("water")),
        ]),
        Compound(vec![
            ("type", id("matching_fluids")),
            ("fluids", id("water")),
        ]),
        Compound(vec![("type", id("unobstructed"))]),
    ];
    let disk = Compound(vec![
        ("type", id("replace_disk")),
        ("offset", offset(-1)),
        ("height", Float(1.0)),
        (
            "radius",
            Compound(vec![
                ("type", id("clamped")),
                ("min", Float(0.0)),
                ("max", Float(16.0)),
                ("value", radius),
            ]),
        ),
        (
            "predicate",
            Compound(vec![
                ("type", id("all_of")),
                ("predicates", List(conditions)),
            ]),
        ),
        (
            "block_state",
            Compound(vec![
                ("id", id("frosted_ice")),
                ("properties", Compound(vec![("age", string("0"))])),
            ]),
        ),
        ("trigger_game_event", id("block_place")),
    ]);
    conditional(disk, all(vec![flag("is_on_ground", true), unmounted()]))
}

fn soul_speed(speed: Tag) -> [(&'static str, Tag); 2] {
    let attribute = |name: &str, amount| {
        Compound(vec![
            ("type", id("attribute")),
            ("amount", amount),
            ("attribute", id(name)),
            ("id", id("enchantment.soul_speed")),
            ("operation", string("add_value")),
        ])
    };
    let boost = sequence(vec![
        attribute("movement_speed", speed),
        attribute("movement_efficiency", Float(1.0)),
    ]);
    let terrain = || {
        Compound(vec![(
            "block",
            Compound(vec![("blocks", string("#minecraft:soul_speed_blocks"))]),
        )])
    };
    let on_sand = || entity("this", Compound(vec![("movement_affected_by", terrain())]));
    let active = Compound(vec![
        ("type", id("enchantment_active_check")),
        ("active", Byte(true)),
    ]);
    let allowed = all(vec![
        unmounted(),
        flag("is_flying", false),
        any(vec![
            on_sand(),
            all(vec![active, flag("is_on_ground", false)]),
        ]),
    ]);
    let wear_test = all(vec![
        chance(Float(0.04)),
        flag("is_on_ground", true),
        on_sand(),
    ]);
    let pair = |effect, test| Compound(vec![("effect", effect), ("requirements", test)]);
    let location = List(vec![pair(boost, allowed), pair(wear(1.0), wear_test)]);
    let moving = || {
        entity(
            "this",
            Compound(vec![
                (
                    "flags",
                    Compound(vec![
                        ("is_flying", Byte(false)),
                        ("is_on_ground", Byte(true)),
                    ]),
                ),
                ("periodic_tick", Int(5)),
                ("movement_affected_by", terrain()),
                (
                    "movement",
                    Compound(vec![(
                        "horizontal_speed",
                        Compound(vec![("min", Float(0.00001))]),
                    )]),
                ),
            ]),
        )
    };
    let particles = Compound(vec![
        ("type", id("spawn_particles")),
        ("particle", Compound(vec![("type", id("soul"))])),
        (
            "horizontal_position",
            Compound(vec![("type", string("in_bounding_box"))]),
        ),
        (
            "vertical_position",
            Compound(vec![
                ("type", string("entity_position")),
                ("offset", Float(0.1)),
            ]),
        ),
        (
            "horizontal_velocity",
            Compound(vec![("movement_scale", Float(-0.2))]),
        ),
        ("vertical_velocity", Compound(vec![("base", Float(0.1))])),
        ("speed", Float(1.0)),
    ]);
    let pitch = Compound(vec![
        ("type", id("uniform")),
        ("min_inclusive", Float(0.6)),
        ("max_exclusive", Float(1.0)),
    ]);
    let occasional = Compound(vec![("type", id("random_chance")), ("chance", Float(0.35))]);
    let audio = sound(id("particle.soul_escape"), pitch, 0.6);
    let tick = List(vec![
        pair(particles, moving()),
        pair(audio, all(vec![occasional, moving()])),
    ]);
    [
        ("minecraft:location_changed", location),
        ("minecraft:tick", tick),
    ]
}
