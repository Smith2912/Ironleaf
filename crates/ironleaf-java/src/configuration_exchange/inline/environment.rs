use super::*;

pub(super) fn dimension(name: &str) -> Tag {
    let nether = name == "the_nether";
    let end = name == "the_end";
    let overworld = !nether && !end;
    let (suffix, ambient, spawn_light, mut attributes) = if nether {
        (
            "nether",
            0.1,
            Int(7),
            vec![
                ("minecraft:visual/ambient_light_color", string("#302821")),
                ("minecraft:visual/fog_start_distance", Float(10.0)),
                ("minecraft:visual/fog_end_distance", Float(96.0)),
                ("minecraft:visual/sky_light_factor", Float(0.0)),
                ("minecraft:visual/sky_light_color", string("#7a7aff")),
                (
                    "minecraft:visual/default_dripstone_particle",
                    Compound(vec![("type", id("dripping_dripstone_lava"))]),
                ),
            ],
        )
    } else if end {
        (
            "end",
            0.25,
            Int(15),
            vec![
                ("minecraft:visual/ambient_light_color", string("#3f473f")),
                ("minecraft:visual/fog_color", string("#181318")),
                ("minecraft:visual/sky_color", string("#000000")),
                ("minecraft:visual/sky_light_color", string("#ac60cd")),
                ("minecraft:visual/sky_light_factor", Float(0.0)),
            ],
        )
    } else {
        (
            "overworld",
            0.0,
            providers::uniform(0, 7),
            vec![
                ("minecraft:visual/ambient_light_color", string("#0a0a0a")),
                ("minecraft:visual/cloud_color", string("#ccffffff")),
                ("minecraft:visual/cloud_height", Float(192.33)),
                ("minecraft:visual/fog_color", string("#c0d8ff")),
                ("minecraft:visual/sky_color", string("#78a7ff")),
            ],
        )
    };
    if !nether {
        attributes.push((
            "minecraft:audio/ambient_sounds",
            Compound(vec![("mood", mood("ambient.cave"))]),
        ));
        attributes.push((
            "minecraft:audio/background_music",
            if end { music("end") } else { game_music(false) },
        ));
    }
    let height = if overworld { 384 } else { 256 };
    let mut fields = vec![
        ("min_y", Int(if overworld { -64 } else { 0 })),
        ("height", Int(height)),
        ("logical_height", Int(if nether { 128 } else { height })),
        ("coordinate_scale", Double(if nether { 8.0 } else { 1.0 })),
        // Match the light engine initialized from DimensionId::has_skylight.
        ("has_skylight", Byte(overworld)),
        ("has_ceiling", Byte(nether || name == "overworld_caves")),
        ("has_fixed_time", Byte(!overworld)),
        ("has_ender_dragon_fight", Byte(end)),
        ("ambient_light", Float(ambient)),
        ("attributes", Compound(attributes)),
        ("monster_spawn_light_level", spawn_light),
        (
            "monster_spawn_block_light_limit",
            Int(if nether { 15 } else { 0 }),
        ),
        (
            "infiniburn",
            Text(format!("#minecraft:infiniburn_{suffix}")),
        ),
        ("timelines", Text(format!("#minecraft:in_{suffix}"))),
    ];
    if nether {
        fields.push(("cardinal_light", string("nether")));
    } else {
        fields.push((
            "default_clock",
            id(if end { "the_end" } else { "overworld" }),
        ));
    }
    if !overworld {
        fields.push(("skybox", string(if end { "end" } else { "none" })));
    }
    Compound(fields)
}

fn mood(sound: &str) -> Tag {
    Compound(vec![
        ("sound", id(sound)),
        ("block_search_extent", Int(8)),
        ("tick_delay", Int(6000)),
        ("offset", Double(2.0)),
    ])
}

fn song(name: &str) -> Tag {
    let mut fields = vec![
        ("sound", id(&format!("music.{name}"))),
        ("min_delay", Int(if name == "end" { 6000 } else { 12000 })),
        ("max_delay", Int(24000)),
    ];
    if name == "end" {
        fields.push(("replace_current_music", Byte(true)));
    }
    Compound(fields)
}

fn music(name: &str) -> Tag {
    Compound(vec![("default", song(name))])
}

fn game_music(water: bool) -> Tag {
    let mut fields = vec![("default", song("game")), ("creative", song("creative"))];
    if water {
        fields.push(("underwater", song("under_water")));
    }
    Compound(fields)
}

fn biome_attributes(name: &str) -> Vec<(&'static str, Tag)> {
    let mut attrs = vec![];
    let fog = match name {
        "basalt_deltas" => "#685f70",
        "warped_forest" => "#1a051a",
        "crimson_forest" => "#330303",
        "soul_sand_valley" => "#1b4745",
        "nether_wastes" => "#330808",
        "pale_garden" => "#817770",
        "sulfur_caves" => "#8cb831",
        "dappled_forest" => "#ccd8e2",
        "mangrove_swamp" => "#c0d8ff",
        _ => "",
    };
    if !fog.is_empty() {
        attrs.push(("minecraft:visual/fog_color", string(fog)));
    }
    let water_fog = match name {
        "warm_ocean" => "#041f33",
        "lukewarm_ocean" | "deep_lukewarm_ocean" => "#041633",
        "mangrove_swamp" => "#4d7a60",
        "swamp" => "#232317",
        "pale_garden" => "#556980",
        "sulfur_caves" => "#17543c",
        "cherry_grove" => "#5db7ef",
        "dappled_forest" => "#375154",
        _ => "",
    };
    if !water_fog.is_empty() {
        attrs.push(("minecraft:visual/water_fog_color", string(water_fog)));
    }
    if name.ends_with("swamp") {
        attrs.push((
            "minecraft:visual/water_fog_end_distance",
            Compound(vec![
                ("modifier", string("multiply")),
                ("argument", Float(0.85)),
            ]),
        ));
    }
    let track = match name {
        "ocean"
        | "cold_ocean"
        | "deep_cold_ocean"
        | "deep_lukewarm_ocean"
        | "deep_ocean"
        | "lukewarm_ocean"
        | "warm_ocean"
        | "river"
        | "frozen_river" => game_music(true),
        "basalt_deltas" | "crimson_forest" | "nether_wastes" | "soul_sand_valley"
        | "warped_forest" => {
            let additions = Compound(vec![
                ("sound", id(&format!("ambient.{name}.additions"))),
                ("tick_chance", Double(0.0111)),
            ]);
            attrs.push((
                "minecraft:audio/ambient_sounds",
                Compound(vec![
                    ("additions", additions),
                    ("loop", id(&format!("ambient.{name}.loop"))),
                    ("mood", mood(&format!("ambient.{name}.mood"))),
                ]),
            ));
            let (particle, prob) = match name {
                "basalt_deltas" => ("white_ash", 0.118093334),
                "crimson_forest" => ("crimson_spore", 0.025),
                "warped_forest" => ("warped_spore", 0.01428),
                "soul_sand_valley" => ("ash", 0.00625),
                _ => ("", 0.0),
            };
            if !particle.is_empty() {
                let entry = Compound(vec![
                    ("particle", Compound(vec![("type", id(particle))])),
                    ("probability", Float(prob)),
                ]);
                attrs.push((
                    "minecraft:visual/ambient_particles",
                    Compound(vec![
                        ("modifier", string("append")),
                        ("argument", List(vec![entry])),
                    ]),
                ));
            }
            music(&format!("nether.{name}"))
        }
        "pale_garden" => {
            attrs.push(("minecraft:audio/music_volume", Float(0.0)));
            Compound(vec![])
        }
        "eroded_badlands" | "wooded_badlands" => music("overworld.badlands"),
        "birch_forest" | "dappled_forest" | "dark_forest" | "old_growth_birch_forest" => {
            music("overworld.forest")
        }
        "old_growth_pine_taiga" | "old_growth_spruce_taiga" => music("overworld.old_growth_taiga"),
        "mangrove_swamp" => music("overworld.swamp"),
        "badlands" | "bamboo_jungle" | "cherry_grove" | "deep_dark" | "desert"
        | "dripstone_caves" | "flower_forest" | "forest" | "frozen_peaks" | "grove"
        | "jagged_peaks" | "jungle" | "lush_caves" | "meadow" | "snowy_slopes"
        | "sparse_jungle" | "stony_peaks" | "sulfur_caves" | "swamp" => {
            music(&format!("overworld.{name}"))
        }
        _ => return attrs,
    };
    attrs.push(("minecraft:audio/background_music", track));
    attrs
}

pub(super) fn biome(name: &str) -> Result<Tag, ExchangeError> {
    // Only client climate, environment and colors belong on the wire.
    let (temp, rain, sky) = match name {
        "badlands" | "eroded_badlands" | "wooded_badlands" | "desert" | "savanna"
        | "savanna_plateau" | "windswept_savanna" => (2.0, 0.0, "#6eb1ff"),
        "basalt_deltas" | "crimson_forest" | "nether_wastes" | "soul_sand_valley"
        | "warped_forest" => (2.0, 0.0, ""),
        "end_barrens" | "end_highlands" | "end_midlands" | "small_end_islands" | "the_end" => {
            (0.5, 0.5, "")
        }
        "bamboo_jungle" | "jungle" => (0.95, 0.9, "#77a8ff"),
        "sparse_jungle" => (0.95, 0.8, "#77a8ff"),
        "mushroom_fields" => (0.9, 1.0, "#77a8ff"),
        "beach" | "deep_dark" | "dripstone_caves" | "plains" | "sunflower_plains"
        | "sulfur_caves" => (0.8, 0.4, "#78a7ff"),
        "swamp" | "mangrove_swamp" => (0.8, 0.9, "#78a7ff"),
        "birch_forest" | "old_growth_birch_forest" => (0.6, 0.6, "#7aa5ff"),
        "cherry_grove" | "meadow" => (0.5, 0.8, "#7ba4ff"),
        "dappled_forest" => (0.6, 0.6, "#7ca3ff"),
        "dark_forest" | "flower_forest" | "forest" => (0.7, 0.8, "#79a6ff"),
        "pale_garden" => (0.7, 0.8, "#b9b9b9"),
        "frozen_ocean" | "frozen_river" | "ice_spikes" | "snowy_plains" => (0.0, 0.5, "#7fa1ff"),
        "frozen_peaks" | "jagged_peaks" => (-0.7, 0.9, "#859dff"),
        "grove" => (-0.2, 0.8, "#81a0ff"),
        "old_growth_pine_taiga" => (0.3, 0.8, "#7ca3ff"),
        "old_growth_spruce_taiga" | "taiga" => (0.25, 0.8, "#7da3ff"),
        "snowy_beach" => (0.05, 0.3, "#7fa1ff"),
        "snowy_slopes" => (-0.3, 0.9, "#829fff"),
        "snowy_taiga" => (-0.5, 0.4, "#839eff"),
        "stony_peaks" => (1.0, 0.3, "#76a8ff"),
        "stony_shore" | "windswept_forest" | "windswept_gravelly_hills" | "windswept_hills" => {
            (0.2, 0.3, "#7da2ff")
        }
        "lush_caves" | "river" | "the_void" => (0.5, 0.5, "#7ba4ff"),
        _ if name.ends_with("ocean") => (0.5, 0.5, "#7ba4ff"),
        _ => return Err(ExchangeError::MissingRegistryValue),
    };
    let water = match name {
        "cherry_grove" => "#5db7ef",
        "cold_ocean" | "deep_cold_ocean" | "snowy_taiga" | "snowy_beach" => "#3d57d6",
        "deep_frozen_ocean" | "frozen_ocean" | "frozen_river" => "#3938c9",
        "lukewarm_ocean" | "deep_lukewarm_ocean" => "#45adf2",
        "warm_ocean" => "#43d5ee",
        "swamp" => "#617b64",
        "mangrove_swamp" => "#3a7a6a",
        "meadow" => "#0e4ecf",
        "dappled_forest" => "#375154",
        "pale_garden" => "#76889d",
        "sulfur_caves" => "#34bf89",
        _ => "#3f76e4",
    };
    let mut effects = vec![("water_color", string(water))];
    match name {
        "badlands" | "eroded_badlands" | "wooded_badlands" => effects.extend([
            ("foliage_color", string("#9e814d")),
            ("grass_color", string("#90814d")),
        ]),
        "cherry_grove" => effects.extend([
            ("foliage_color", string("#b6db61")),
            ("grass_color", string("#b6db61")),
        ]),
        "swamp" | "mangrove_swamp" => effects.extend([
            ("grass_color_modifier", string("swamp")),
            (
                "foliage_color",
                string(if name == "swamp" {
                    "#6a7039"
                } else {
                    "#8db127"
                }),
            ),
            ("dry_foliage_color", string("#7b5334")),
        ]),
        "dark_forest" => effects.extend([
            ("grass_color_modifier", string("dark_forest")),
            ("dry_foliage_color", string("#7b5334")),
        ]),
        "dappled_forest" => effects.extend([
            ("grass_color", string("#df6827")),
            ("foliage_color", string("#e68e30")),
            ("dry_foliage_color", string("#8c3a04")),
        ]),
        "pale_garden" => effects.extend([
            ("grass_color", string("#778272")),
            ("foliage_color", string("#878d76")),
            ("dry_foliage_color", string("#a0a69c")),
        ]),
        "sulfur_caves" => effects.push(("grass_color", string("#aba64f"))),
        _ => {}
    }
    let mut attrs = biome_attributes(name);
    if !sky.is_empty() {
        attrs.push(("minecraft:visual/sky_color", string(sky)));
    }
    let mut fields = vec![
        (
            "has_precipitation",
            Byte(rain > 0.0 && !sky.is_empty() && name != "the_void"),
        ),
        ("temperature", Float(temp)),
        ("downfall", Float(rain)),
        ("effects", Compound(effects)),
        ("attributes", Compound(attrs)),
    ];
    if name.ends_with("frozen_ocean") {
        fields.push(("temperature_modifier", string("frozen")));
    }
    Ok(Compound(fields))
}

fn keyframe(ticks: i32, value: Tag) -> Tag {
    Compound(vec![("ticks", Int(ticks)), ("value", value)])
}

pub(super) fn timeline(name: &str) -> Tag {
    let mut fields = vec![("clock", id("overworld"))];
    if name != "early_game" {
        fields.push((
            "period_ticks",
            Int(if name == "moon" { 192000 } else { 24000 }),
        ));
    }
    let mut tracks = vec![];
    if name == "moon" {
        let phases = [
            "full_moon",
            "waning_gibbous",
            "third_quarter",
            "waning_crescent",
            "new_moon",
            "waxing_crescent",
            "first_quarter",
            "waxing_gibbous",
        ];
        let frames = phases
            .iter()
            .enumerate()
            .map(|(i, p)| keyframe(i as i32 * 24000, string(p)))
            .collect();
        tracks.push((
            "minecraft:visual/moon_phase",
            Compound(vec![("keyframes", List(frames))]),
        ));
    } else if name == "day" {
        let marker = |t| Compound(vec![("ticks", Int(t)), ("show_in_commands", Byte(true))]);
        fields.push((
            "time_markers",
            Compound(vec![
                ("minecraft:day", marker(1000)),
                ("minecraft:noon", marker(6000)),
                ("minecraft:night", marker(13000)),
                ("minecraft:midnight", marker(18000)),
                ("minecraft:roll_village_siege", Int(18000)),
                ("minecraft:wake_up_from_sleep", Int(0)),
            ]),
        ));
        let stars = [
            (92, 0.037),
            (627, 0.0),
            (11373, 0.0),
            (11732, 0.016),
            (11959, 0.044),
            (12399, 0.143),
            (12729, 0.258),
            (13228, 0.5),
            (22772, 0.5),
            (23032, 0.364),
            (23356, 0.225),
            (23758, 0.101),
        ];
        tracks.push((
            "minecraft:visual/star_brightness",
            Compound(vec![
                ("modifier", string("maximum")),
                (
                    "keyframes",
                    List(
                        stars
                            .into_iter()
                            .map(|(t, v)| keyframe(t, Float(v)))
                            .collect(),
                    ),
                ),
            ]),
        ));
        let dusk = [
            (71, "#5fefa333"),
            (310, "#29f5ba33"),
            (565, "#06fbd433"),
            (730, "#00ffe533"),
            (11270, "#00ffe533"),
            (11397, "#04fcd833"),
            (11522, "#0ff9cb33"),
            (11690, "#29f5ba33"),
            (11929, "#5fefa333"),
            (12243, "#b1e78733"),
            (12358, "#cce47e33"),
            (12512, "#e9e07233"),
            (12613, "#f6dd6b33"),
            (12732, "#feda6333"),
            (12841, "#fed75c33"),
            (13035, "#ecd25133"),
            (13252, "#c1cc4733"),
            (13775, "#36be3733"),
            (13888, "#1fbb3533"),
            (14039, "#09b73333"),
            (14192, "#00b33333"),
        ];
        let dawn = std::iter::once((21807, "#00b23333"))
            .chain(dusk[9..20].iter().rev().map(|&(t, c)| (36000 - t, c)));
        let colors = dusk
            .into_iter()
            .chain(dawn)
            .map(|(t, c)| keyframe(t, string(c)))
            .collect();
        tracks.push((
            "minecraft:visual/sunrise_sunset_color",
            Compound(vec![("keyframes", List(colors))]),
        ));
        tracks.push((
            "minecraft:audio/firefly_bush_sounds",
            Compound(vec![
                ("modifier", string("or")),
                (
                    "keyframes",
                    List(vec![
                        keyframe(12600, Byte(true)),
                        keyframe(23401, Byte(false)),
                    ]),
                ),
            ]),
        ));
        for (key, angle) in [
            ("minecraft:visual/sun_angle", 0.0),
            ("minecraft:visual/star_angle", 0.0),
            ("minecraft:visual/moon_angle", 180.0),
        ] {
            let curve = List(
                [0.362, 0.241, 0.638, 0.759]
                    .into_iter()
                    .map(Float)
                    .collect(),
            );
            tracks.push((
                key,
                Compound(vec![
                    ("ease", Compound(vec![("cubic_bezier", curve)])),
                    (
                        "keyframes",
                        List(vec![
                            keyframe(6000, Float(360.0 + angle)),
                            keyframe(6000, Float(angle)),
                        ]),
                    ),
                ]),
            ));
        }
        for (key, day, night) in [
            ("minecraft:visual/sky_color", "#ffffff", "#000000"),
            ("minecraft:visual/fog_color", "#ffffff", "#0f0f16"),
            ("minecraft:visual/cloud_color", "#ffffffff", "#ff191926"),
            ("minecraft:visual/sky_light_color", "#ffffff", "#7a7aff"),
            ("minecraft:visual/sky_light_factor", "", ""),
        ] {
            let times = if key.contains("sky_light") {
                [730, 11270, 13140, 22860]
            } else {
                [133, 11867, 13670, 22330]
            };
            let frames = times
                .into_iter()
                .map(|t| {
                    let light = t < 12000;
                    keyframe(
                        t,
                        if day.is_empty() {
                            Float(if light { 1.0 } else { 0.24 })
                        } else {
                            string(if light { day } else { night })
                        },
                    )
                })
                .collect();
            tracks.push((
                key,
                Compound(vec![
                    ("modifier", string("multiply")),
                    ("keyframes", List(frames)),
                ]),
            ));
        }
    }
    fields.push(("tracks", Compound(tracks)));
    Compound(fields)
}
