use super::*;

pub(super) fn variant(kind: &str, name: &str) -> Tag {
    if kind == "wolf" {
        let base = if name == "pale" {
            "entity/wolf/wolf".into()
        } else {
            format!("entity/wolf/wolf_{name}")
        };
        let set = |suffix: &str| {
            Compound(vec![
                ("wild", id(&format!("{base}{suffix}"))),
                ("tame", id(&format!("{base}_tame{suffix}"))),
                ("angry", id(&format!("{base}_angry{suffix}"))),
            ])
        };
        return Compound(vec![("assets", set("")), ("baby_assets", set("_baby"))]);
    }
    let asset = match (kind, name) {
        ("zombie_nautilus", "warm") => "entity/nautilus/zombie_nautilus_coral".into(),
        ("zombie_nautilus", _) => "entity/nautilus/zombie_nautilus".into(),
        _ => format!("entity/{kind}/{kind}_{name}"),
    };
    let mut fields = vec![("asset_id", id(&asset))];
    if !matches!(kind, "frog" | "zombie_nautilus") {
        fields.push(("baby_asset_id", id(&format!("{asset}_baby"))));
    }
    if matches!(
        (kind, name),
        ("cow" | "pig" | "chicken", "cold") | ("cow" | "zombie_nautilus", "warm")
    ) {
        fields.push(("model", string(name)));
    }
    Compound(fields)
}

pub(super) fn sounds(kind: &str, name: &str) -> Tag {
    let mut keys = vec!["ambient_sound", "hurt_sound", "death_sound"];
    if kind != "cat" {
        keys.push("step_sound");
    }
    match kind {
        "pig" => keys.push("eat_sound"),
        "wolf" => keys.extend(["pant_sound", "growl_sound", "whine_sound"]),
        "cat" => keys.extend([
            "eat_sound",
            "beg_for_food_sound",
            "hiss_sound",
            "purr_sound",
            "purreow_sound",
            "stray_ambient_sound",
        ]),
        _ => {}
    }
    let set = |baby: bool| {
        Compound(
            keys.iter()
                .map(|&key| {
                    let event = key.trim_end_matches("_sound");
                    let voice = if baby {
                        format!("baby_{kind}")
                    } else if name == "classic" || (event == "step" && kind != "cow") {
                        kind.to_owned()
                    } else {
                        format!("{kind}_{name}")
                    };
                    (key, id(&format!("entity.{voice}.{event}")))
                })
                .collect(),
        )
    };
    if kind == "cow" {
        set(false)
    } else {
        Compound(vec![
            ("adult_sounds", set(false)),
            ("baby_sounds", set(true)),
        ])
    }
}

pub(super) fn painting(name: &str) -> Tag {
    let (width, height) = match name {
        "alban" | "aztec" | "aztec2" | "bomb" | "kebab" | "meditative" | "plant" | "wasteland" => {
            (1, 1)
        }
        "backyard" | "pond" => (3, 4),
        "bouquet" | "cavebird" | "cotan" | "dennis" | "endboss" | "fern" | "owlemons"
        | "sunflowers" | "tides" => (3, 3),
        "burning_skull" | "orb" | "pigscene" | "pointer" | "unpacked" => (4, 4),
        "changing" | "fighters" | "finding" | "lowmist" | "passage" => (4, 2),
        "courbet" | "creebet" | "pool" | "sea" | "sunset" => (2, 1),
        "donkey_kong" | "skeleton" => (4, 3),
        "graham" | "prairie_ride" | "wanderer" => (1, 2),
        _ => (2, 2),
    };
    let caption = |field: &str, color: &str| {
        Compound(vec![
            (
                "translate",
                Text(format!("painting.minecraft.{name}.{field}")),
            ),
            ("color", string(color)),
        ])
    };
    let mut fields = vec![
        ("asset_id", id(name)),
        ("width", Int(width)),
        ("height", Int(height)),
        ("title", caption("title", "yellow")),
    ];
    if !matches!(name, "earth" | "fire" | "water" | "wind" | "wither") {
        fields.push(("author", caption("author", "gray")));
    }
    Compound(fields)
}

pub(super) fn sulfur(name: &str) -> Result<Tag, ExchangeError> {
    // Horizontal and vertical impulse, audio cooldown and threshold, then
    // resistance, bounce, friction and air drag deltas.
    let (h, v, delay, threshold, resist, bounce, friction, drag) = match name {
        "bouncy" => (0.4125, 0.105, 0.7, 0.3, -2.0, 0.9, -0.7, -0.99),
        "explosive" => (0.4125, 0.09, 0.7, 0.1, -1.0, 0.5, -0.7, -0.7),
        "fast_flat" => (0.9125, 0.09, 0.9, 0.03, -1.0, 0.5, -0.8, -0.99),
        "fast_sliding" => (0.6625, 0.09, 1.0, 0.05, 0.5, 0.1, -0.95, -0.99),
        "high_resistance" => (0.4125, 0.09, 0.7, 0.03, 0.7, 0.2, 0.0, -0.99),
        "hot" => (0.4125, 0.09, 0.7, 0.2, -1.0, 0.5, -0.7, -0.9),
        "light" => (0.4125, 0.18, 0.7, 0.2, -1.0, 1.0, -0.7, 0.8),
        "regular" => (0.4125, 0.09, 0.5, 0.2, -1.0, 0.5, -0.7, -0.9),
        "slow_bouncy" => (0.4125, 0.24, 0.5, 0.05, 0.4, 0.6, -0.7, -0.95),
        "slow_flat" => (0.4125, 0.105, 0.9, 0.03, 0.5, 0.4, -0.6, -0.9),
        "slow_sliding" => (0.4125, 0.09, 1.0, 0.02, 0.8, 0.1, -0.95, -0.99),
        "sticky" => (0.4125, 0.09, 0.5, 0.05, -2.0, 0.0, 1.0, -0.99),
        _ => return Err(ExchangeError::MissingRegistryValue),
    };
    let modifier = |attr: &str, amount, mul| {
        let op = if mul { "mul" } else { "add" };
        Compound(vec![
            ("attribute", id(attr)),
            ("amount", Double(amount)),
            ("id", id(&format!("{name}_{op}_{attr}"))),
            (
                "operation",
                string(if mul {
                    "add_multiplied_total"
                } else {
                    "add_value"
                }),
            ),
        ])
    };
    let mut fields = vec![
        (
            "items",
            Text(format!("#minecraft:sulfur_cube_archetype/{name}")),
        ),
        (
            "buoyant",
            Byte(matches!(
                name,
                "bouncy" | "explosive" | "hot" | "light" | "regular"
            )),
        ),
        (
            "attribute_modifiers",
            List(vec![
                modifier("knockback_resistance", resist, false),
                modifier("explosion_knockback_resistance", resist, false),
                modifier("bounciness", bounce, false),
                modifier("friction_modifier", friction, true),
                modifier("air_drag_modifier", drag, true),
            ]),
        ),
        (
            "knockback_modifiers",
            Compound(vec![
                ("horizontal_power", Float(h)),
                ("vertical_power", Float(v)),
            ]),
        ),
        (
            "sound_settings",
            Compound(vec![
                ("hit_sound", id(&format!("entity.sulfur_cube.{name}.hit"))),
                ("push_sound", id(&format!("entity.sulfur_cube.{name}.push"))),
                ("push_sound_cooldown", Float(delay)),
                ("push_sound_impulse_threshold", Float(threshold)),
            ]),
        ),
    ];
    if name == "hot" {
        fields.push((
            "contact_damage",
            Compound(vec![
                ("amount", Float(1.0)),
                ("attribute_to_source", Byte(false)),
                ("damage_type", id("sulfur_cube_hot")),
            ]),
        ));
    }
    if name == "explosive" {
        fields.push((
            "explosion",
            Compound(vec![
                ("causes_fire", Byte(false)),
                ("fuse", Int(120)),
                ("power", Int(3)),
            ]),
        ));
    }
    Ok(Compound(fields))
}
