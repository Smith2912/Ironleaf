//! Protocol 777 fallback. The selected registry stream is the authority for
//! names and ordinals. Never use identifiers supplied in the peer's reply.
use super::*;
use configuration_nested::{
    NbtValue,
    builder::{self, RegistryEntryInput, RegistryInput},
};

impl ConfigurationExchange {
    pub(super) fn inline_registry_values(&mut self) -> Result<(), ExchangeError> {
        let finish = self.core_finish_start.ok_or(ExchangeError::InvalidPlan)?;
        let mut remaining = &self.data[..finish];
        let mut next = Vec::new();
        let mut budget = self
            .limits
            .maximum_queued_bytes
            .checked_sub(self.offer.len() + self.data.len() - finish)
            .ok_or(ExchangeError::QueueLimit)?;
        let mut work = self.limits.maximum_validation_work;
        while !remaining.is_empty() {
            let limits = self.limits.frame;
            let (id, payload, consumed) = if let Some(threshold) = self.compression_threshold {
                let frame = decode_compressed(remaining, threshold, limits)
                    .map_err(ExchangeError::Wire)?
                    .ok_or(ExchangeError::InvalidPlan)?;
                (frame.id, frame.payload, frame.consumed)
            } else {
                let frame = decode_uncompressed(remaining, limits)
                    .map_err(ExchangeError::Wire)?
                    .ok_or(ExchangeError::InvalidPlan)?;
                (
                    frame.id,
                    std::borrow::Cow::Borrowed(frame.payload),
                    frame.consumed,
                )
            };
            let encoded;
            let bytes = match id {
                7 => {
                    let body = registry(&payload, self.limits.nested, &mut work)?;
                    encoded = match self.compression_threshold {
                        Some(threshold) => encode_compressed(id, &body, threshold, limits),
                        None => encode_uncompressed(id, &body, limits),
                    }
                    .map_err(ExchangeError::Wire)?;
                    &encoded[..]
                }
                0x0e => &remaining[..consumed],
                _ => return Err(ExchangeError::InvalidPlan),
            };
            budget = budget
                .checked_sub(bytes.len())
                .ok_or(ExchangeError::QueueLimit)?;
            next.try_reserve(bytes.len())
                .map_err(|_| ExchangeError::AllocationCapacity)?;
            next.extend_from_slice(bytes);
            remaining = &remaining[consumed..];
        }
        // Keep Finish separately drainable, and commit only after every frame
        // has passed the same bounds and compression policy as the core path.
        let offset = next.len();
        next.try_reserve(self.data.len() - finish)
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        next.extend_from_slice(&self.data[finish..]);
        self.data = next;
        self.core_finish_start = Some(offset);
        Ok(())
    }
}

fn registry(
    payload: &[u8],
    limits: NestedLimits,
    work: &mut usize,
) -> Result<Vec<u8>, ExchangeError> {
    let ClientboundNested::RegistryData { registry, entries } =
        configuration_nested::decode_clientbound(7, payload, limits)
            .map_err(ExchangeError::Nested)?
    else {
        return Err(ExchangeError::InvalidPlan);
    };
    debit_name(registry, work)?;
    let mut roots = Vec::with_capacity(entries.len());
    let mut available = limits.maximum_nbt_bytes;
    for entry in entries.iter() {
        let entry = entry.map_err(ExchangeError::Nested)?;
        debit_name(entry.name, work)?;
        let value = definition(path(registry)?, path(entry.name)?)?;
        let bytes = value.encode(limits.nbt)?;
        available = available
            .checked_sub(bytes.len())
            .ok_or(ExchangeError::Nested(NestedError::NbtByteLimit))?;
        *work = work
            .checked_sub(bytes.len())
            .ok_or(ExchangeError::WorkLimit)?;
        roots.push((entry.name, bytes));
    }
    let inputs = roots
        .iter()
        .map(|(name, bytes)| {
            Ok(RegistryEntryInput {
                name,
                value: NbtValue::from_encoded(bytes, limits).map_err(ExchangeError::Nested)?,
            })
        })
        .collect::<Result<Vec<_>, ExchangeError>>()?;
    builder::encode_registry_data(
        RegistryInput {
            registry,
            entries: &inputs,
        },
        limits,
    )
    .map_err(|e| match e {
        builder::BuilderError::Nested(err) => ExchangeError::Nested(err),
        _ => ExchangeError::InvalidPlan,
    })
}

fn path(name: &str) -> Result<&str, ExchangeError> {
    name.strip_prefix("minecraft:")
        .ok_or(ExchangeError::MissingRegistryValue)
}

// Only used for fixed, locally constructed definitions. All strings are ASCII
// without NUL, the common subset of UTF-8 and Java modified UTF-8.
enum Tag {
    Byte(bool),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Text(String),
    List(Vec<Tag>),
    Compound(Vec<(&'static str, Tag)>),
}

impl Tag {
    fn id(&self) -> u8 {
        match self {
            Self::Byte(_) => 1,
            Self::Int(_) => 3,
            Self::Long(_) => 4,
            Self::Float(_) => 5,
            Self::Double(_) => 6,
            Self::Text(_) => 8,
            Self::List(_) => 9,
            Self::Compound(_) => 10,
        }
    }

    fn encode(&self, limits: NbtLimits) -> Result<Vec<u8>, ExchangeError> {
        let mut bytes = vec![self.id()];
        self.write(&mut bytes, limits, 1)?;
        Ok(bytes)
    }

    fn write(
        &self,
        out: &mut Vec<u8>,
        limits: NbtLimits,
        depth: usize,
    ) -> Result<(), ExchangeError> {
        let text = |out: &mut Vec<u8>, value: &str| -> Result<(), ExchangeError> {
            if !value.is_ascii()
                || value.contains('\0')
                || value.len() > limits.maximum_string_bytes
            {
                return Err(ExchangeError::InvalidPlan);
            }
            let len = u16::try_from(value.len()).map_err(|_| ExchangeError::InvalidPlan)?;
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(value.as_bytes());
            Ok(())
        };
        if depth > limits.maximum_depth {
            return Err(ExchangeError::InvalidPlan);
        }
        match self {
            Self::Byte(b) => out.push(u8::from(*b)),
            Self::Int(n) => out.extend_from_slice(&n.to_be_bytes()),
            Self::Long(n) => out.extend_from_slice(&n.to_be_bytes()),
            Self::Float(n) => out.extend_from_slice(&n.to_be_bytes()),
            Self::Double(n) => out.extend_from_slice(&n.to_be_bytes()),
            Self::Text(s) => text(out, s)?,
            Self::List(items) => {
                let id = items.first().map_or(0, Tag::id);
                if items.len() > limits.maximum_collection_length
                    || items.iter().any(|v| v.id() != id)
                {
                    return Err(ExchangeError::InvalidPlan);
                }
                out.push(id);
                out.extend_from_slice(&(items.len() as i32).to_be_bytes());
                for item in items {
                    item.write(out, limits, depth + 1)?;
                }
            }
            Self::Compound(fields) => {
                for (key, value) in fields {
                    out.push(value.id());
                    text(out, key)?;
                    value.write(out, limits, depth + 1)?;
                }
                out.push(0);
            }
        }
        if out.len() > limits.maximum_bytes {
            return Err(ExchangeError::Nested(NestedError::NbtByteLimit));
        }
        Ok(())
    }
}

use Tag::{Byte, Compound, Double, Float, Int, List, Long, Text};
fn string(s: &str) -> Tag {
    Text(s.to_owned())
}
fn id(s: &str) -> Tag {
    Text(format!("minecraft:{s}"))
}
fn translate(key: String) -> Tag {
    Compound(vec![("translate", Text(key))])
}

mod entities;
mod environment;
mod equipment;
mod providers;

fn definition(registry: &str, name: &str) -> Result<Tag, ExchangeError> {
    let description = || translate(format!("{registry}.minecraft.{name}"));
    Ok(match registry {
        "worldgen/biome" => environment::biome(name)?,
        "dimension_type" => environment::dimension(name),
        // Clocks are unit records. The key itself identifies the clock.
        "world_clock" => Compound(vec![]),
        "timeline" => environment::timeline(name),
        "damage_type" => equipment::damage(name),
        "enchantment" => equipment::enchantment(name)?,
        "block_transformer" => providers::transformer(name),
        "worldgen/block_state_provider" => providers::provider(name)?,
        "sulfur_cube_archetype" => entities::sulfur(name)?,
        "painting_variant" => entities::painting(name),
        "banner_pattern" => Compound(vec![
            ("asset_id", id(name)),
            (
                "translation_key",
                Text(format!("block.minecraft.banner.{name}")),
            ),
        ]),
        "decorated_pot_pattern" => {
            Compound(vec![("asset_id", id(&format!("{name}_pottery_pattern")))])
        }
        "trim_pattern" => Compound(vec![
            ("asset_id", id(name)),
            ("description", description()),
            ("decal", Byte(false)),
        ]),
        "trim_material" => {
            let color = match name {
                "amethyst" => "#9A5CC6",
                "copper" => "#B4684D",
                "diamond" => "#6EECD2",
                "emerald" => "#11A036",
                "gold" => "#DEB12D",
                "iron" => "#ECECEC",
                "lapis" => "#416E97",
                "netherite" => "#625859",
                "quartz" => "#E3D4C4",
                "redstone" => "#971607",
                "resin" => "#FC7812",
                _ => return Err(ExchangeError::MissingRegistryValue),
            };
            Compound(vec![
                ("palette_id", id(&format!("trim/{name}"))),
                (
                    "description",
                    Compound(vec![
                        ("color", string(color)),
                        ("translate", Text(format!("trim_material.minecraft.{name}"))),
                    ]),
                ),
            ])
        }
        "chat_type" => chat(name)?,
        "instrument" => {
            let index = [
                "ponder", "sing", "seek", "feel", "admire", "call", "yearn", "dream",
            ]
            .iter()
            .position(|s| name.strip_suffix("_goat_horn") == Some(*s))
            .ok_or(ExchangeError::MissingRegistryValue)?;
            Compound(vec![
                ("sound_event", id(&format!("item.goat_horn.sound.{index}"))),
                ("use_duration", Float(7.0)),
                ("range", Float(256.0)),
                ("description", description()),
            ])
        }
        "jukebox_song" => {
            let (seconds, signal) = match name {
                "13" => (178, 1),
                "cat" => (185, 2),
                "blocks" => (345, 3),
                "chirp" => (185, 4),
                "far" => (174, 5),
                "mall" => (197, 6),
                "mellohi" => (96, 7),
                "stal" => (150, 8),
                "strad" => (188, 9),
                "ward" => (251, 10),
                "11" => (71, 11),
                "wait" => (238, 12),
                "pigstep" => (149, 13),
                "otherside" => (195, 14),
                "5" => (178, 15),
                "relic" => (218, 14),
                "precipice" => (299, 13),
                "creator" => (176, 12),
                "creator_music_box" => (73, 11),
                "tears" => (175, 10),
                "lava_chicken" => (134, 9),
                "bounce" => (234, 8),
                _ => return Err(ExchangeError::MissingRegistryValue),
            };
            Compound(vec![
                ("sound_event", id(&format!("music_disc.{name}"))),
                ("description", description()),
                ("length_in_seconds", Float(seconds as f32)),
                ("comparator_output", Int(signal)),
            ])
        }
        "test_environment" => Compound(vec![("type", id("all_of")), ("definitions", List(vec![]))]),
        "test_instance" => Compound(vec![
            ("type", id("function")),
            ("environment", id("default")),
            ("function", id(name)),
            ("structure", id("empty")),
            ("required", Byte(false)),
            ("max_ticks", Int(1)),
            ("setup_ticks", Int(1)),
        ]),
        "dialog" => {
            let links = name == "server_links";
            let mut fields = vec![
                ("type", id(if links { name } else { "dialog_list" })),
                ("title", translate(format!("menu.{name}.title"))),
                ("external_title", translate(format!("menu.{name}"))),
                ("button_width", Int(310)),
                ("columns", Int(1)),
                (
                    "exit_action",
                    Compound(vec![
                        ("label", translate("gui.back".into())),
                        ("width", Int(200)),
                    ]),
                ),
            ];
            if !links {
                fields.push((
                    "dialogs",
                    string(if name == "custom_options" {
                        "#minecraft:pause_screen_additions"
                    } else {
                        "#minecraft:quick_actions"
                    }),
                ));
            }
            Compound(fields)
        }
        _ if registry.ends_with("_sound_variant") => {
            entities::sounds(registry.trim_end_matches("_sound_variant"), name)
        }
        _ if registry.ends_with("_variant") => {
            entities::variant(registry.trim_end_matches("_variant"), name)
        }
        _ => return Err(ExchangeError::MissingRegistryValue),
    })
}

fn chat(name: &str) -> Result<Tag, ExchangeError> {
    let key = match name {
        "chat" => "chat.type.text",
        "emote_command" => "chat.type.emote",
        "say_command" => "chat.type.announcement",
        "msg_command_incoming" => "commands.message.display.incoming",
        "msg_command_outgoing" => "commands.message.display.outgoing",
        "team_msg_command_incoming" => "chat.type.team.text",
        "team_msg_command_outgoing" => "chat.type.team.sent",
        _ => return Err(ExchangeError::MissingRegistryValue),
    };
    let decoration = |narration: bool| {
        let mut params = vec![string("sender"), string("content")];
        let mut fields = vec![];
        if !narration && name.starts_with("team_") {
            params.insert(0, string("target"));
        } else if !narration && name.starts_with("msg_") {
            if name.ends_with("outgoing") {
                params[0] = string("target");
            }
            fields.push((
                "style",
                Compound(vec![("color", string("gray")), ("italic", Byte(true))]),
            ));
        }
        fields.push((
            "translation_key",
            string(if narration && name != "emote_command" {
                "chat.type.text.narrate"
            } else {
                key
            }),
        ));
        fields.push(("parameters", List(params)));
        Compound(fields)
    };
    Ok(Compound(vec![
        ("chat", decoration(false)),
        ("narration", decoration(true)),
    ]))
}
