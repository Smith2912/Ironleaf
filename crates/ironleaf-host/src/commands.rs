//! Minecraft 26.3 command parsing, Brigadier wire tree generation, and tab-completion.

use core::fmt;
use ironleaf_java::multiplayer_packets::{
    ClientboundMultiplayer, CommandArgumentParserWire, CommandNodeEntryWire, CommandNodeStubWire,
    CommandSuggestionEntryWire,
};

mod multiplayer;
pub use multiplayer::MultiplayerCommand;

const NODE_TYPE_ROOT: u8 = 0x00;
const NODE_TYPE_LITERAL: u8 = 0x01;
const NODE_TYPE_ARGUMENT: u8 = 0x02;
const NODE_FLAG_EXECUTABLE: u8 = 0x04;
const NODE_FLAG_REDIRECT: u8 = 0x08;
const NODE_FLAG_CUSTOM_SUGGESTIONS: u8 = 0x10;
const NODE_FLAG_RESTRICTED: u8 = 0x20;

const PARSER_BOOL: i32 = 0;
const PARSER_BLOCK_POS: i32 = 8;
const PARSER_VEC3: i32 = 10;
const PARSER_BLOCK_STATE: i32 = 12;
const PARSER_ITEM_STACK: i32 = 14;
const PARSER_ITEM_PREDICATE: i32 = 15;
const PARSER_MESSAGE: i32 = 20;
const PARSER_ROTATION: i32 = 29;
const PARSER_GAME_MODE: i32 = 42;
const PARSER_RESOURCE_OR_TAG: i32 = 44;
const PARSER_RESOURCE_OR_TAG_KEY: i32 = 45;
const PARSER_RESOURCE: i32 = 46;

const STRING_SINGLE_WORD: i32 = 0;
const STRING_GREEDY_PHRASE: i32 = 2;

const ENTITY_FLAGS_ENTITIES: u8 = 0;
const ENTITY_FLAGS_SINGLE_ENTITY: u8 = 1;
const ENTITY_FLAGS_PLAYERS: u8 = 2;
const ENTITY_FLAGS_SINGLE_PLAYER: u8 = 3;

const GIVE_MIN_COUNT: i32 = 1;
const GIVE_MAX_COUNT: i32 = 6400;
const EFFECT_MAX_SECONDS: i32 = 1_000_000;

/// A coordinate argument that may be absolute or tilde-relative (`~`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoordArg {
    pub value: f64,
    pub relative: bool,
}

impl CoordArg {
    /// Creates an absolute coordinate.
    pub const fn absolute(value: f64) -> Self {
        Self {
            value,
            relative: false,
        }
    }

    /// Creates a tilde-relative coordinate offset.
    pub const fn relative(value: f64) -> Self {
        Self {
            value,
            relative: true,
        }
    }

    /// Resolves this coordinate against `origin`.
    pub fn resolve(self, origin: f64) -> f64 {
        if self.relative {
            origin + self.value
        } else {
            self.value
        }
    }
}

/// Time query target for `/time query`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeQueryKind {
    DayTime,
    GameTime,
    Day,
}

/// Subcommands supported by `/time`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeSubcommand {
    Query(TimeQueryKind),
    Set(i64),
    Add(i64),
    Freeze,
    Resume,
}

/// Target specification for `/teleport` and `/tp`.
#[derive(Debug, Clone, PartialEq)]
pub enum TeleportSpec {
    Coords {
        target: Option<String>,
        x: CoordArg,
        y: CoordArg,
        z: CoordArg,
        yaw: Option<f32>,
        pitch: Option<f32>,
    },
    Entity {
        source: Option<String>,
        dest: String,
    },
}

/// Target kind for `/locate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocateKind {
    Structure,
    Biome,
}

/// Weather state for `/weather`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherMode {
    Clear,
    Rain,
    Thunder,
}

/// Subcommands supported by `/effect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectSubcommand {
    Give {
        target: String,
        effect: String,
        seconds: Option<i32>,
        amplifier: u8,
        hide_particles: bool,
    },
    Clear {
        target: String,
        effect: Option<String>,
    },
}

/// Placement mode for `/setblock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetBlockMode {
    Replace,
    Destroy,
    Keep,
}

/// Placement mode for `/fill`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillMode {
    Replace,
    Destroy,
    Keep,
    Outline,
    Hollow,
}

/// Action for `/experience` and `/xp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XpAction {
    Add,
    Set,
    Query,
}

/// Unit for `/experience` and `/xp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XpUnit {
    Points,
    Levels,
}

/// Parsed representation of a Minecraft slash command.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedCommand {
    Multiplayer(MultiplayerCommand),
    Help {
        command: Option<String>,
    },
    List {
        uuids: bool,
    },
    Time(TimeSubcommand),
    Schedule {
        name: String,
        delay: Option<u64>,
        replace: bool,
    },
    GameMode {
        mode: u8,
        target: Option<String>,
    },
    Teleport(TeleportSpec),
    Give {
        target: String,
        item: String,
        count: i32,
    },
    Clear {
        target: Option<String>,
        item: Option<String>,
        max_count: Option<i32>,
    },
    Seed,
    Locate {
        kind: LocateKind,
        id: String,
    },
    Weather {
        mode: WeatherMode,
        duration_seconds: Option<i32>,
    },
    GameRule {
        rule: String,
        value: Option<String>,
    },
    Kill {
        target: Option<String>,
    },
    Effect(EffectSubcommand),
    Summon {
        entity: String,
        x: Option<CoordArg>,
        y: Option<CoordArg>,
        z: Option<CoordArg>,
    },
    SetBlock {
        x: CoordArg,
        y: CoordArg,
        z: CoordArg,
        block: String,
        mode: SetBlockMode,
    },
    Fill {
        x1: CoordArg,
        y1: CoordArg,
        z1: CoordArg,
        x2: CoordArg,
        y2: CoordArg,
        z2: CoordArg,
        block: String,
        mode: FillMode,
    },
    Experience {
        action: XpAction,
        target: String,
        amount: i32,
        unit: XpUnit,
    },
    Difficulty {
        level: Option<u8>,
    },
    Say {
        message: String,
    },
    Tell {
        target: String,
        message: String,
    },
    SpawnPoint {
        target: Option<String>,
        x: Option<CoordArg>,
        y: Option<CoordArg>,
        z: Option<CoordArg>,
    },
    SetWorldSpawn {
        x: Option<CoordArg>,
        y: Option<CoordArg>,
        z: Option<CoordArg>,
    },
}

/// Error returned when parsing a command string fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandParseError {
    EmptyInput,
    UnterminatedQuote,
    UnknownCommand(String),
    MissingArgument(&'static str),
    UnexpectedArgument(String),
    InvalidArgument { name: &'static str, value: String },
    InvalidNumber { name: &'static str, value: String },
    InvalidCoordinate { axis: &'static str, value: String },
}

impl fmt::Display for CommandParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => f.write_str("empty command input"),
            Self::UnterminatedQuote => f.write_str("unterminated quoted string"),
            Self::UnknownCommand(cmd) => write!(f, "unknown command: {cmd}"),
            Self::MissingArgument(name) => write!(f, "missing required argument: {name}"),
            Self::UnexpectedArgument(arg) => write!(f, "unexpected extra argument: {arg}"),
            Self::InvalidArgument { name, value } => {
                write!(f, "invalid argument for {name}: {value}")
            }
            Self::InvalidNumber { name, value } => write!(f, "invalid number for {name}: {value}"),
            Self::InvalidCoordinate { axis, value } => {
                write!(f, "invalid coordinate for {axis}: {value}")
            }
        }
    }
}

impl std::error::Error for CommandParseError {}

#[derive(Debug, Clone)]
struct Token {
    value: String,
    start: usize,
}

fn read_next_token(raw: &str, mut i: usize) -> Result<Option<(Token, usize)>, CommandParseError> {
    let bytes = raw.as_bytes();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() {
        return Ok(None);
    }
    let start = i;
    let value = if bytes[i] == b'"' {
        i += 1;
        let mut out = String::new();
        let mut closed = false;
        while i < bytes.len() {
            let ch = raw[i..]
                .chars()
                .next()
                .ok_or(CommandParseError::EmptyInput)?;
            if ch == '"' {
                i += ch.len_utf8();
                closed = true;
                break;
            } else if ch == '\\' {
                i += 1;
                let escaped = raw[i..]
                    .chars()
                    .next()
                    .ok_or(CommandParseError::UnterminatedQuote)?;
                out.push(escaped);
                i += escaped.len_utf8();
            } else {
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        if !closed {
            return Err(CommandParseError::UnterminatedQuote);
        }
        out
    } else {
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        raw[start..i].to_owned()
    };
    Ok(Some((Token { value, start }, i)))
}

fn tokenize_command(raw: &str) -> Result<Vec<Token>, CommandParseError> {
    let mut i = 0;
    let mut tokens = Vec::new();
    while let Some((tok, next_i)) = read_next_token(raw, i)? {
        tokens.push(tok);
        i = next_i;
    }
    Ok(tokens)
}

fn parse_first_token_and_rest(raw: &str) -> Result<(Token, &str), CommandParseError> {
    let Some((tok, next_i)) = read_next_token(raw, 0)? else {
        return Err(CommandParseError::EmptyInput);
    };
    Ok((tok, raw[next_i..].trim_start()))
}

fn ensure_no_extra(args: &[Token], expected_max: usize) -> Result<(), CommandParseError> {
    if let Some(extra) = args.get(expected_max) {
        Err(CommandParseError::UnexpectedArgument(extra.value.clone()))
    } else {
        Ok(())
    }
}

fn req_arg<'a>(
    args: &'a [Token],
    idx: usize,
    name: &'static str,
) -> Result<&'a str, CommandParseError> {
    args.get(idx)
        .map(|t| t.value.as_str())
        .ok_or(CommandParseError::MissingArgument(name))
}

fn parse_coord(axis: &'static str, token: &str) -> Result<CoordArg, CommandParseError> {
    if let Some(rest) = token.strip_prefix('~') {
        if rest.is_empty() {
            return Ok(CoordArg::relative(0.0));
        }
        let val: f64 = rest
            .parse()
            .map_err(|_| CommandParseError::InvalidCoordinate {
                axis,
                value: token.to_owned(),
            })?;
        if !val.is_finite() {
            return Err(CommandParseError::InvalidCoordinate {
                axis,
                value: token.to_owned(),
            });
        }
        Ok(CoordArg::relative(val))
    } else {
        let val: f64 = token
            .parse()
            .map_err(|_| CommandParseError::InvalidCoordinate {
                axis,
                value: token.to_owned(),
            })?;
        if !val.is_finite() {
            return Err(CommandParseError::InvalidCoordinate {
                axis,
                value: token.to_owned(),
            });
        }
        Ok(CoordArg::absolute(val))
    }
}

fn parse_coords3(
    args: &[Token],
    offset: usize,
    axes: [&'static str; 3],
) -> Result<(CoordArg, CoordArg, CoordArg), CommandParseError> {
    let x = parse_coord(axes[0], req_arg(args, offset, axes[0])?)?;
    let y = parse_coord(axes[1], req_arg(args, offset + 1, axes[1])?)?;
    let z = parse_coord(axes[2], req_arg(args, offset + 2, axes[2])?)?;
    Ok((x, y, z))
}

fn parse_i32(name: &'static str, token: &str) -> Result<i32, CommandParseError> {
    token
        .parse::<i32>()
        .map_err(|_| CommandParseError::InvalidNumber {
            name,
            value: token.to_owned(),
        })
}

fn parse_f32_finite(name: &'static str, token: &str) -> Result<f32, CommandParseError> {
    let v = token
        .parse::<f32>()
        .map_err(|_| CommandParseError::InvalidNumber {
            name,
            value: token.to_owned(),
        })?;
    if !v.is_finite() {
        return Err(CommandParseError::InvalidNumber {
            name,
            value: token.to_owned(),
        });
    }
    Ok(v)
}

fn parse_time_ticks(
    token: &str,
    allow_named: bool,
    allow_negative: bool,
) -> Result<i64, CommandParseError> {
    if allow_named {
        match token.to_ascii_lowercase().as_str() {
            "day" => return Ok(1000),
            "noon" => return Ok(6000),
            "night" => return Ok(13000),
            "midnight" => return Ok(18000),
            "sunrise" => return Ok(23000),
            _ => {}
        }
    }
    let (num_str, multiplier) = if let Some(s) = token.strip_suffix('d') {
        (s, 24_000_i64)
    } else if let Some(s) = token.strip_suffix('s') {
        (s, 20_i64)
    } else if let Some(s) = token.strip_suffix('t') {
        (s, 1_i64)
    } else {
        (token, 1_i64)
    };
    let raw: i64 = num_str
        .parse()
        .map_err(|_| CommandParseError::InvalidNumber {
            name: "time",
            value: token.to_owned(),
        })?;
    let ticks = raw
        .checked_mul(multiplier)
        .ok_or_else(|| CommandParseError::InvalidNumber {
            name: "time",
            value: token.to_owned(),
        })?;
    if !allow_negative && ticks < 0 {
        return Err(CommandParseError::InvalidNumber {
            name: "time",
            value: token.to_owned(),
        });
    }
    Ok(ticks)
}

fn parse_entity_token(name: &'static str, token: &str) -> Result<String, CommandParseError> {
    if token.is_empty() || token.starts_with('~') || token.starts_with('^') {
        return Err(CommandParseError::InvalidArgument {
            name,
            value: token.to_owned(),
        });
    }
    Ok(token.to_owned())
}

fn parse_time_command(args: &[Token]) -> Result<ParsedCommand, CommandParseError> {
    let sub = req_arg(args, 0, "subcommand")?.to_ascii_lowercase();
    match sub.as_str() {
        "query" => {
            let kind_tok = req_arg(args, 1, "query")?.to_ascii_lowercase();
            ensure_no_extra(args, 2)?;
            let kind = match kind_tok.as_str() {
                "daytime" => TimeQueryKind::DayTime,
                "gametime" => TimeQueryKind::GameTime,
                "day" => TimeQueryKind::Day,
                _ => {
                    return Err(CommandParseError::InvalidArgument {
                        name: "query",
                        value: kind_tok,
                    });
                }
            };
            Ok(ParsedCommand::Time(TimeSubcommand::Query(kind)))
        }
        "set" => {
            let val = req_arg(args, 1, "time")?;
            ensure_no_extra(args, 2)?;
            Ok(ParsedCommand::Time(TimeSubcommand::Set(parse_time_ticks(
                val, true, false,
            )?)))
        }
        "add" => {
            let val = req_arg(args, 1, "time")?;
            ensure_no_extra(args, 2)?;
            Ok(ParsedCommand::Time(TimeSubcommand::Add(parse_time_ticks(
                val, false, true,
            )?)))
        }
        "freeze" => {
            ensure_no_extra(args, 1)?;
            Ok(ParsedCommand::Time(TimeSubcommand::Freeze))
        }
        "resume" => {
            ensure_no_extra(args, 1)?;
            Ok(ParsedCommand::Time(TimeSubcommand::Resume))
        }
        _ => Err(CommandParseError::InvalidArgument {
            name: "subcommand",
            value: sub,
        }),
    }
}

fn parse_teleport_command(args: &[Token]) -> Result<ParsedCommand, CommandParseError> {
    let spec = match args.len() {
        0 => return Err(CommandParseError::MissingArgument("destination")),
        1 => TeleportSpec::Entity {
            source: None,
            dest: parse_entity_token("destination", &args[0].value)?,
        },
        2 => TeleportSpec::Entity {
            source: Some(parse_entity_token("source", &args[0].value)?),
            dest: parse_entity_token("destination", &args[1].value)?,
        },
        3 => {
            let (x, y, z) = parse_coords3(args, 0, ["x", "y", "z"])?;
            TeleportSpec::Coords {
                target: None,
                x,
                y,
                z,
                yaw: None,
                pitch: None,
            }
        }
        4 => {
            let target = parse_entity_token("target", &args[0].value)?;
            let (x, y, z) = parse_coords3(args, 1, ["x", "y", "z"])?;
            TeleportSpec::Coords {
                target: Some(target),
                x,
                y,
                z,
                yaw: None,
                pitch: None,
            }
        }
        5 => {
            let (x, y, z) = parse_coords3(args, 0, ["x", "y", "z"])?;
            let yaw = parse_f32_finite("yaw", &args[3].value)?;
            let pitch = parse_f32_finite("pitch", &args[4].value)?;
            TeleportSpec::Coords {
                target: None,
                x,
                y,
                z,
                yaw: Some(yaw),
                pitch: Some(pitch),
            }
        }
        6 => {
            let target = parse_entity_token("target", &args[0].value)?;
            let (x, y, z) = parse_coords3(args, 1, ["x", "y", "z"])?;
            let yaw = parse_f32_finite("yaw", &args[4].value)?;
            let pitch = parse_f32_finite("pitch", &args[5].value)?;
            TeleportSpec::Coords {
                target: Some(target),
                x,
                y,
                z,
                yaw: Some(yaw),
                pitch: Some(pitch),
            }
        }
        _ => return Err(CommandParseError::UnexpectedArgument(args[6].value.clone())),
    };
    Ok(ParsedCommand::Teleport(spec))
}

fn parse_effect_command(args: &[Token]) -> Result<ParsedCommand, CommandParseError> {
    let sub = req_arg(args, 0, "subcommand")?.to_ascii_lowercase();
    match sub.as_str() {
        "give" => {
            let target = parse_entity_token("target", req_arg(args, 1, "target")?)?;
            let effect = req_arg(args, 2, "effect")?.to_owned();
            ensure_no_extra(args, 6)?;
            let seconds = match args.get(3) {
                None => None,
                Some(tok) if tok.value.eq_ignore_ascii_case("infinite") => Some(-1),
                Some(tok) => {
                    let s = parse_i32("seconds", &tok.value)?;
                    if !(1..=EFFECT_MAX_SECONDS).contains(&s) {
                        return Err(CommandParseError::InvalidNumber {
                            name: "seconds",
                            value: tok.value.clone(),
                        });
                    }
                    Some(s)
                }
            };
            let amplifier = match args.get(4) {
                None => 0,
                Some(tok) => {
                    let amp = parse_i32("amplifier", &tok.value)?;
                    u8::try_from(amp).map_err(|_| CommandParseError::InvalidNumber {
                        name: "amplifier",
                        value: tok.value.clone(),
                    })?
                }
            };
            let hide_particles = match args.get(5) {
                None => false,
                Some(tok) => match tok.value.to_ascii_lowercase().as_str() {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(CommandParseError::InvalidArgument {
                            name: "hideParticles",
                            value: tok.value.clone(),
                        });
                    }
                },
            };
            Ok(ParsedCommand::Effect(EffectSubcommand::Give {
                target,
                effect,
                seconds,
                amplifier,
                hide_particles,
            }))
        }
        "clear" => {
            ensure_no_extra(args, 3)?;
            let target = match args.get(1) {
                None => "@s".to_owned(),
                Some(tok) => parse_entity_token("target", &tok.value)?,
            };
            let effect = args.get(2).map(|t| t.value.clone());
            Ok(ParsedCommand::Effect(EffectSubcommand::Clear {
                target,
                effect,
            }))
        }
        _ => Err(CommandParseError::InvalidArgument {
            name: "subcommand",
            value: sub,
        }),
    }
}

fn parse_xp_unit(token: &str) -> Result<XpUnit, CommandParseError> {
    match token.to_ascii_lowercase().as_str() {
        "points" => Ok(XpUnit::Points),
        "levels" => Ok(XpUnit::Levels),
        _ => Err(CommandParseError::InvalidArgument {
            name: "unit",
            value: token.to_owned(),
        }),
    }
}

fn parse_experience_command(args: &[Token]) -> Result<ParsedCommand, CommandParseError> {
    let action_tok = req_arg(args, 0, "action")?.to_ascii_lowercase();
    let action = match action_tok.as_str() {
        "add" => XpAction::Add,
        "set" => XpAction::Set,
        "query" => XpAction::Query,
        _ => {
            return Err(CommandParseError::InvalidArgument {
                name: "action",
                value: action_tok,
            });
        }
    };
    let target = parse_entity_token("target", req_arg(args, 1, "target")?)?;
    match action {
        XpAction::Query => {
            let unit = parse_xp_unit(req_arg(args, 2, "unit")?)?;
            ensure_no_extra(args, 3)?;
            Ok(ParsedCommand::Experience {
                action,
                target,
                amount: 0,
                unit,
            })
        }
        XpAction::Add | XpAction::Set => {
            let amount_tok = req_arg(args, 2, "amount")?;
            let amount = parse_i32("amount", amount_tok)?;
            if action == XpAction::Set && amount < 0 {
                return Err(CommandParseError::InvalidNumber {
                    name: "amount",
                    value: amount_tok.to_owned(),
                });
            }
            ensure_no_extra(args, 4)?;
            let unit = match args.get(3) {
                Some(tok) => parse_xp_unit(&tok.value)?,
                None => XpUnit::Points,
            };
            Ok(ParsedCommand::Experience {
                action,
                target,
                amount,
                unit,
            })
        }
    }
}

/// Parses a single Minecraft command line (with optional leading `/`).
pub fn parse_command(input: &str) -> Result<ParsedCommand, CommandParseError> {
    let trimmed = input.trim_start();
    if trimmed.is_empty() {
        return Err(CommandParseError::EmptyInput);
    }
    let body = trimmed.strip_prefix('/').unwrap_or(trimmed).trim_start();
    if body.is_empty() {
        return Err(CommandParseError::EmptyInput);
    }

    let (cmd_tok, after_cmd) = parse_first_token_and_rest(body)?;
    let cmd = cmd_tok.value.to_ascii_lowercase();

    if multiplayer::roots(4).any(|name| name == cmd) {
        return multiplayer::parse(&cmd, after_cmd);
    }
    match cmd.as_str() {
        "say" => {
            if after_cmd.is_empty() {
                return Err(CommandParseError::MissingArgument("message"));
            }
            return Ok(ParsedCommand::Say {
                message: after_cmd.to_owned(),
            });
        }
        "tell" | "msg" | "w" => {
            let (target_tok, message) = parse_first_token_and_rest(after_cmd)
                .map_err(|_| CommandParseError::MissingArgument("target"))?;
            let target = parse_entity_token("target", &target_tok.value)?;
            if message.is_empty() {
                return Err(CommandParseError::MissingArgument("message"));
            }
            return Ok(ParsedCommand::Tell {
                target,
                message: message.to_owned(),
            });
        }
        _ => {}
    }

    let tokens = tokenize_command(body)?;
    let args = &tokens[1..];

    match cmd.as_str() {
        "help" => {
            let command = if args.is_empty() {
                None
            } else {
                Some(
                    args.iter()
                        .map(|t| t.value.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            };
            Ok(ParsedCommand::Help { command })
        }
        "list" => {
            ensure_no_extra(args, 1)?;
            let uuids = match args.first() {
                None => false,
                Some(tok) if tok.value.eq_ignore_ascii_case("uuids") => true,
                Some(tok) => {
                    return Err(CommandParseError::InvalidArgument {
                        name: "uuids",
                        value: tok.value.clone(),
                    });
                }
            };
            Ok(ParsedCommand::List { uuids })
        }
        "schedule" => {
            let action = req_arg(args, 0, "action")?;
            let name = req_arg(args, 1, "function")?.to_owned();
            let (delay, replace) = match action {
                "function" => {
                    ensure_no_extra(args, 4)?;
                    let ticks = parse_time_ticks(req_arg(args, 2, "time")?, false, false)?;
                    if ticks == 0 {
                        return Err(CommandParseError::InvalidNumber {
                            name: "time",
                            value: ticks.to_string(),
                        });
                    }
                    let replace = match args.get(3).map(|t| t.value.as_str()) {
                        None | Some("replace") => true,
                        Some("append") => false,
                        Some(other) => {
                            return Err(CommandParseError::InvalidArgument {
                                name: "mode",
                                value: other.to_owned(),
                            });
                        }
                    };
                    (Some(ticks as u64), replace)
                }
                "clear" => {
                    ensure_no_extra(args, 2)?;
                    (None, false)
                }
                _ => {
                    return Err(CommandParseError::InvalidArgument {
                        name: "action",
                        value: action.to_owned(),
                    });
                }
            };
            Ok(ParsedCommand::Schedule {
                name,
                delay,
                replace,
            })
        }
        "time" => parse_time_command(args),
        "gamemode" => {
            let mode_tok = req_arg(args, 0, "gamemode")?.to_ascii_lowercase();
            let mode = match mode_tok.as_str() {
                "survival" | "0" => 0,
                "creative" | "1" => 1,
                "adventure" | "2" => 2,
                "spectator" | "3" => 3,
                _ => {
                    return Err(CommandParseError::InvalidArgument {
                        name: "gamemode",
                        value: mode_tok,
                    });
                }
            };
            ensure_no_extra(args, 2)?;
            let target = match args.get(1) {
                None => None,
                Some(tok) => Some(parse_entity_token("target", &tok.value)?),
            };
            Ok(ParsedCommand::GameMode { mode, target })
        }
        "teleport" | "tp" => parse_teleport_command(args),
        "give" => {
            let target = parse_entity_token("target", req_arg(args, 0, "target")?)?;
            let item = req_arg(args, 1, "item")?.to_owned();
            ensure_no_extra(args, 3)?;
            let count = match args.get(2) {
                None => 1,
                Some(tok) => parse_i32("count", &tok.value)?.clamp(GIVE_MIN_COUNT, GIVE_MAX_COUNT),
            };
            Ok(ParsedCommand::Give {
                target,
                item,
                count,
            })
        }
        "clear" => {
            ensure_no_extra(args, 3)?;
            let target = match args.first() {
                None => None,
                Some(tok) => Some(parse_entity_token("target", &tok.value)?),
            };
            let item = args.get(1).map(|t| t.value.clone());
            let max_count = match args.get(2) {
                None => None,
                Some(tok) => {
                    let count = parse_i32("maxCount", &tok.value)?;
                    if count < 0 {
                        return Err(CommandParseError::InvalidNumber {
                            name: "maxCount",
                            value: tok.value.clone(),
                        });
                    }
                    Some(count)
                }
            };
            Ok(ParsedCommand::Clear {
                target,
                item,
                max_count,
            })
        }
        "seed" => {
            ensure_no_extra(args, 0)?;
            Ok(ParsedCommand::Seed)
        }
        "locate" => {
            let kind_tok = req_arg(args, 0, "kind")?.to_ascii_lowercase();
            let kind = match kind_tok.as_str() {
                "structure" => LocateKind::Structure,
                "biome" => LocateKind::Biome,
                _ => {
                    return Err(CommandParseError::InvalidArgument {
                        name: "kind",
                        value: kind_tok,
                    });
                }
            };
            let id = req_arg(args, 1, "id")?.to_owned();
            ensure_no_extra(args, 2)?;
            Ok(ParsedCommand::Locate { kind, id })
        }
        "weather" => {
            let mode_tok = req_arg(args, 0, "mode")?.to_ascii_lowercase();
            let mode = match mode_tok.as_str() {
                "clear" => WeatherMode::Clear,
                "rain" => WeatherMode::Rain,
                "thunder" => WeatherMode::Thunder,
                _ => {
                    return Err(CommandParseError::InvalidArgument {
                        name: "mode",
                        value: mode_tok,
                    });
                }
            };
            ensure_no_extra(args, 2)?;
            let duration_seconds = match args.get(1) {
                None => None,
                Some(tok) => {
                    let raw = tok.value.strip_suffix('s').unwrap_or(&tok.value);
                    let secs = parse_i32("duration", raw)?;
                    if secs < 1 {
                        return Err(CommandParseError::InvalidNumber {
                            name: "duration",
                            value: tok.value.clone(),
                        });
                    }
                    Some(secs)
                }
            };
            Ok(ParsedCommand::Weather {
                mode,
                duration_seconds,
            })
        }
        "gamerule" => {
            let rule = req_arg(args, 0, "rule")?.to_owned();
            ensure_no_extra(args, 2)?;
            let value = args.get(1).map(|t| t.value.clone());
            Ok(ParsedCommand::GameRule { rule, value })
        }
        "kill" => {
            ensure_no_extra(args, 1)?;
            let target = match args.first() {
                None => None,
                Some(tok) => Some(parse_entity_token("target", &tok.value)?),
            };
            Ok(ParsedCommand::Kill { target })
        }
        "effect" => parse_effect_command(args),
        "summon" => {
            let entity = req_arg(args, 0, "entity")?.to_owned();
            match args.len() {
                1 => Ok(ParsedCommand::Summon {
                    entity,
                    x: None,
                    y: None,
                    z: None,
                }),
                4 => {
                    let (x, y, z) = parse_coords3(args, 1, ["x", "y", "z"])?;
                    Ok(ParsedCommand::Summon {
                        entity,
                        x: Some(x),
                        y: Some(y),
                        z: Some(z),
                    })
                }
                2 => Err(CommandParseError::MissingArgument("y")),
                3 => Err(CommandParseError::MissingArgument("z")),
                _ => Err(CommandParseError::UnexpectedArgument(args[4].value.clone())),
            }
        }
        "setblock" => {
            let (x, y, z) = parse_coords3(args, 0, ["x", "y", "z"])?;
            let block = req_arg(args, 3, "block")?.to_owned();
            ensure_no_extra(args, 5)?;
            let mode = match args.get(4) {
                None => SetBlockMode::Replace,
                Some(tok) => match tok.value.to_ascii_lowercase().as_str() {
                    "replace" => SetBlockMode::Replace,
                    "destroy" => SetBlockMode::Destroy,
                    "keep" => SetBlockMode::Keep,
                    _ => {
                        return Err(CommandParseError::InvalidArgument {
                            name: "mode",
                            value: tok.value.clone(),
                        });
                    }
                },
            };
            Ok(ParsedCommand::SetBlock {
                x,
                y,
                z,
                block,
                mode,
            })
        }
        "fill" => {
            let (x1, y1, z1) = parse_coords3(args, 0, ["x1", "y1", "z1"])?;
            let (x2, y2, z2) = parse_coords3(args, 3, ["x2", "y2", "z2"])?;
            let block = req_arg(args, 6, "block")?.to_owned();
            ensure_no_extra(args, 8)?;
            let mode = match args.get(7) {
                None => FillMode::Replace,
                Some(tok) => match tok.value.to_ascii_lowercase().as_str() {
                    "replace" => FillMode::Replace,
                    "destroy" => FillMode::Destroy,
                    "keep" => FillMode::Keep,
                    "outline" => FillMode::Outline,
                    "hollow" => FillMode::Hollow,
                    _ => {
                        return Err(CommandParseError::InvalidArgument {
                            name: "mode",
                            value: tok.value.clone(),
                        });
                    }
                },
            };
            Ok(ParsedCommand::Fill {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                block,
                mode,
            })
        }
        "experience" | "xp" => parse_experience_command(args),
        "difficulty" => {
            ensure_no_extra(args, 1)?;
            let level = match args.first() {
                None => None,
                Some(tok) => {
                    let lvl = match tok.value.to_ascii_lowercase().as_str() {
                        "peaceful" | "0" => 0,
                        "easy" | "1" => 1,
                        "normal" | "2" => 2,
                        "hard" | "3" => 3,
                        _ => {
                            return Err(CommandParseError::InvalidArgument {
                                name: "difficulty",
                                value: tok.value.clone(),
                            });
                        }
                    };
                    Some(lvl)
                }
            };
            Ok(ParsedCommand::Difficulty { level })
        }
        "spawnpoint" => match args.len() {
            0 => Ok(ParsedCommand::SpawnPoint {
                target: None,
                x: None,
                y: None,
                z: None,
            }),
            1 => Ok(ParsedCommand::SpawnPoint {
                target: Some(parse_entity_token("target", &args[0].value)?),
                x: None,
                y: None,
                z: None,
            }),
            3 => {
                let (x, y, z) = parse_coords3(args, 0, ["x", "y", "z"])?;
                Ok(ParsedCommand::SpawnPoint {
                    target: None,
                    x: Some(x),
                    y: Some(y),
                    z: Some(z),
                })
            }
            4 => {
                let target = parse_entity_token("target", &args[0].value)?;
                let (x, y, z) = parse_coords3(args, 1, ["x", "y", "z"])?;
                Ok(ParsedCommand::SpawnPoint {
                    target: Some(target),
                    x: Some(x),
                    y: Some(y),
                    z: Some(z),
                })
            }
            2 => Err(CommandParseError::MissingArgument("z")),
            _ => Err(CommandParseError::UnexpectedArgument(args[4].value.clone())),
        },
        "setworldspawn" => match args.len() {
            0 => Ok(ParsedCommand::SetWorldSpawn {
                x: None,
                y: None,
                z: None,
            }),
            3 => {
                let (x, y, z) = parse_coords3(args, 0, ["x", "y", "z"])?;
                Ok(ParsedCommand::SetWorldSpawn {
                    x: Some(x),
                    y: Some(y),
                    z: Some(z),
                })
            }
            1 => Err(CommandParseError::MissingArgument("y")),
            2 => Err(CommandParseError::MissingArgument("z")),
            _ => Err(CommandParseError::UnexpectedArgument(args[3].value.clone())),
        },
        _ => Err(CommandParseError::UnknownCommand(cmd)),
    }
}

struct CommandTreeBuilder {
    entries: Vec<CommandNodeEntryWire>,
}

impl CommandTreeBuilder {
    fn new() -> Self {
        Self {
            entries: vec![CommandNodeEntryWire {
                flags: NODE_TYPE_ROOT,
                children: Vec::new(),
                redirect: None,
                stub: CommandNodeStubWire::Root,
            }],
        }
    }

    fn push_node(&mut self, parent: i32, entry: CommandNodeEntryWire) -> i32 {
        let idx = self.entries.len() as i32;
        self.entries.push(entry);
        if let Some(parent_entry) = self.entries.get_mut(parent as usize) {
            parent_entry.children.push(idx);
        }
        idx
    }

    fn add_literal(&mut self, parent: i32, name: &str, executable: bool, restricted: bool) -> i32 {
        let mut flags = NODE_TYPE_LITERAL;
        if executable {
            flags |= NODE_FLAG_EXECUTABLE;
        }
        if restricted {
            flags |= NODE_FLAG_RESTRICTED;
        }
        self.push_node(
            parent,
            CommandNodeEntryWire {
                flags,
                children: Vec::new(),
                redirect: None,
                stub: CommandNodeStubWire::Literal {
                    name: name.to_owned(),
                },
            },
        )
    }

    fn add_redirect_literal(
        &mut self,
        parent: i32,
        name: &str,
        target: i32,
        restricted: bool,
    ) -> i32 {
        let mut flags = NODE_TYPE_LITERAL | NODE_FLAG_REDIRECT;
        if restricted {
            flags |= NODE_FLAG_RESTRICTED;
        }
        self.push_node(
            parent,
            CommandNodeEntryWire {
                flags,
                children: Vec::new(),
                redirect: Some(target),
                stub: CommandNodeStubWire::Literal {
                    name: name.to_owned(),
                },
            },
        )
    }

    fn add_argument(
        &mut self,
        parent: i32,
        name: &str,
        parser: CommandArgumentParserWire,
        executable: bool,
        suggestion_id: Option<&str>,
    ) -> i32 {
        let mut flags = NODE_TYPE_ARGUMENT;
        if executable {
            flags |= NODE_FLAG_EXECUTABLE;
        }
        if suggestion_id.is_some() {
            flags |= NODE_FLAG_CUSTOM_SUGGESTIONS;
        }
        self.push_node(
            parent,
            CommandNodeEntryWire {
                flags,
                children: Vec::new(),
                redirect: None,
                stub: CommandNodeStubWire::Argument {
                    name: name.to_owned(),
                    parser,
                    suggestion_id: suggestion_id.map(str::to_owned),
                },
            },
        )
    }
}

/// Builds the `ClientboundCommandsPacket` (`0x10`) Brigadier graph for `permission_level`.
///
/// Op commands are gated out when `permission_level < 2`, while `/help`, `/list`,
/// `/tell` (`/msg`, `/w`), and `/seed` remain available to all players.
pub fn build_commands_packet(permission_level: u8) -> ClientboundMultiplayer {
    let mut b = CommandTreeBuilder::new();
    let root = 0;

    // /help [command]
    let help = b.add_literal(root, "help", true, false);
    b.add_argument(
        help,
        "command",
        CommandArgumentParserWire::String {
            mode: STRING_GREEDY_PHRASE,
        },
        true,
        None,
    );

    // /list [uuids]
    let list = b.add_literal(root, "list", true, false);
    b.add_literal(list, "uuids", true, false);

    // /tell <target> <message> (+ /msg, /w)
    let tell = b.add_literal(root, "tell", false, false);
    let tell_target = b.add_argument(
        tell,
        "targets",
        CommandArgumentParserWire::Entity {
            flags: ENTITY_FLAGS_PLAYERS,
        },
        false,
        None,
    );
    b.add_argument(
        tell_target,
        "message",
        CommandArgumentParserWire::Singleton(PARSER_MESSAGE),
        true,
        None,
    );
    b.add_redirect_literal(root, "msg", tell, false);
    b.add_redirect_literal(root, "w", tell, false);

    // /seed
    b.add_literal(root, "seed", true, false);

    if permission_level >= 2 {
        let schedule = b.add_literal(root, "schedule", false, true);
        for action in ["clear", "function"] {
            let sub = b.add_literal(schedule, action, false, false);
            b.add_argument(
                sub,
                "arguments",
                CommandArgumentParserWire::String {
                    mode: STRING_GREEDY_PHRASE,
                },
                true,
                None,
            );
        }
        // /time
        let time = b.add_literal(root, "time", false, true);
        let time_query = b.add_literal(time, "query", false, false);
        b.add_literal(time_query, "daytime", true, false);
        b.add_literal(time_query, "gametime", true, false);
        b.add_literal(time_query, "day", true, false);
        let time_set = b.add_literal(time, "set", false, false);
        b.add_argument(
            time_set,
            "time",
            CommandArgumentParserWire::Time { min: 0 },
            true,
            Some("minecraft:ask_server"),
        );
        let time_add = b.add_literal(time, "add", false, false);
        b.add_argument(
            time_add,
            "time",
            CommandArgumentParserWire::Time { min: i32::MIN },
            true,
            None,
        );
        b.add_literal(time, "freeze", true, false);
        b.add_literal(time, "resume", true, false);

        // /gamemode <gamemode> [target]
        let gamemode = b.add_literal(root, "gamemode", false, true);
        let gm_mode = b.add_argument(
            gamemode,
            "gamemode",
            CommandArgumentParserWire::Singleton(PARSER_GAME_MODE),
            true,
            None,
        );
        b.add_argument(
            gm_mode,
            "target",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_PLAYERS,
            },
            true,
            None,
        );

        // /teleport (+ /tp)
        let teleport = b.add_literal(root, "teleport", false, true);
        b.add_argument(
            teleport,
            "location",
            CommandArgumentParserWire::Singleton(PARSER_VEC3),
            true,
            None,
        );
        b.add_argument(
            teleport,
            "destination",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_SINGLE_ENTITY,
            },
            true,
            None,
        );
        let tp_targets = b.add_argument(
            teleport,
            "targets",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_ENTITIES,
            },
            false,
            None,
        );
        let tp_target_loc = b.add_argument(
            tp_targets,
            "location",
            CommandArgumentParserWire::Singleton(PARSER_VEC3),
            true,
            None,
        );
        b.add_argument(
            tp_target_loc,
            "rotation",
            CommandArgumentParserWire::Singleton(PARSER_ROTATION),
            true,
            None,
        );
        b.add_argument(
            tp_targets,
            "destination",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_SINGLE_ENTITY,
            },
            true,
            None,
        );
        b.add_redirect_literal(root, "tp", teleport, true);

        // /give <targets> <item> [count]
        let give = b.add_literal(root, "give", false, true);
        let give_targets = b.add_argument(
            give,
            "targets",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_PLAYERS,
            },
            false,
            None,
        );
        let give_item = b.add_argument(
            give_targets,
            "item",
            CommandArgumentParserWire::Singleton(PARSER_ITEM_STACK),
            true,
            None,
        );
        b.add_argument(
            give_item,
            "count",
            CommandArgumentParserWire::Integer {
                min: Some(GIVE_MIN_COUNT),
                max: Some(GIVE_MAX_COUNT),
            },
            true,
            None,
        );

        // /clear [targets] [item] [maxCount]
        let clear = b.add_literal(root, "clear", true, true);
        let clear_targets = b.add_argument(
            clear,
            "targets",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_PLAYERS,
            },
            true,
            None,
        );
        let clear_item = b.add_argument(
            clear_targets,
            "item",
            CommandArgumentParserWire::Singleton(PARSER_ITEM_PREDICATE),
            true,
            None,
        );
        b.add_argument(
            clear_item,
            "maxCount",
            CommandArgumentParserWire::Integer {
                min: Some(0),
                max: None,
            },
            true,
            None,
        );

        // /locate <structure|biome> <id>
        let locate = b.add_literal(root, "locate", false, true);
        let locate_structure = b.add_literal(locate, "structure", false, false);
        b.add_argument(
            locate_structure,
            "structure",
            CommandArgumentParserWire::Registry {
                type_id: PARSER_RESOURCE_OR_TAG_KEY,
                registry_key: "minecraft:worldgen/structure".to_owned(),
            },
            true,
            None,
        );
        let locate_biome = b.add_literal(locate, "biome", false, false);
        b.add_argument(
            locate_biome,
            "biome",
            CommandArgumentParserWire::Registry {
                type_id: PARSER_RESOURCE_OR_TAG,
                registry_key: "minecraft:worldgen/biome".to_owned(),
            },
            true,
            None,
        );

        // /weather <clear|rain|thunder> [duration]
        let weather = b.add_literal(root, "weather", false, true);
        for mode in ["clear", "rain", "thunder"] {
            let mode_node = b.add_literal(weather, mode, true, false);
            b.add_argument(
                mode_node,
                "duration",
                CommandArgumentParserWire::Time { min: 1 },
                true,
                None,
            );
        }

        // /gamerule <rule> [value]
        let gamerule = b.add_literal(root, "gamerule", false, true);
        let gr_rule = b.add_argument(
            gamerule,
            "rule",
            CommandArgumentParserWire::String {
                mode: STRING_SINGLE_WORD,
            },
            true,
            Some("minecraft:ask_server"),
        );
        b.add_argument(
            gr_rule,
            "value",
            CommandArgumentParserWire::String {
                mode: STRING_SINGLE_WORD,
            },
            true,
            None,
        );

        // /kill [targets]
        let kill = b.add_literal(root, "kill", true, true);
        b.add_argument(
            kill,
            "targets",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_ENTITIES,
            },
            true,
            None,
        );

        // /effect <give|clear>
        let effect = b.add_literal(root, "effect", false, true);
        let eff_give = b.add_literal(effect, "give", false, false);
        let eff_give_targets = b.add_argument(
            eff_give,
            "targets",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_ENTITIES,
            },
            false,
            None,
        );
        let eff_give_effect = b.add_argument(
            eff_give_targets,
            "effect",
            CommandArgumentParserWire::Registry {
                type_id: PARSER_RESOURCE,
                registry_key: "minecraft:mob_effect".to_owned(),
            },
            true,
            None,
        );
        let eff_give_seconds = b.add_argument(
            eff_give_effect,
            "seconds",
            CommandArgumentParserWire::Integer {
                min: Some(1),
                max: Some(EFFECT_MAX_SECONDS),
            },
            true,
            None,
        );
        let eff_give_amp = b.add_argument(
            eff_give_seconds,
            "amplifier",
            CommandArgumentParserWire::Integer {
                min: Some(0),
                max: Some(255),
            },
            true,
            None,
        );
        b.add_argument(
            eff_give_amp,
            "hideParticles",
            CommandArgumentParserWire::Singleton(PARSER_BOOL),
            true,
            None,
        );
        let eff_inf = b.add_literal(eff_give_effect, "infinite", true, false);
        let eff_inf_amp = b.add_argument(
            eff_inf,
            "amplifier",
            CommandArgumentParserWire::Integer {
                min: Some(0),
                max: Some(255),
            },
            true,
            None,
        );
        b.add_argument(
            eff_inf_amp,
            "hideParticles",
            CommandArgumentParserWire::Singleton(PARSER_BOOL),
            true,
            None,
        );

        let eff_clear = b.add_literal(effect, "clear", true, false);
        let eff_clear_targets = b.add_argument(
            eff_clear,
            "targets",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_ENTITIES,
            },
            true,
            None,
        );
        b.add_argument(
            eff_clear_targets,
            "effect",
            CommandArgumentParserWire::Registry {
                type_id: PARSER_RESOURCE,
                registry_key: "minecraft:mob_effect".to_owned(),
            },
            true,
            None,
        );

        // /summon <entity> [pos]
        let summon = b.add_literal(root, "summon", false, true);
        let summon_entity = b.add_argument(
            summon,
            "entity",
            CommandArgumentParserWire::Registry {
                type_id: PARSER_RESOURCE,
                registry_key: "minecraft:entity_type".to_owned(),
            },
            true,
            Some("minecraft:summonable_entities"),
        );
        b.add_argument(
            summon_entity,
            "pos",
            CommandArgumentParserWire::Singleton(PARSER_VEC3),
            true,
            None,
        );

        // /setblock <pos> <block> [replace|destroy|keep]
        let setblock = b.add_literal(root, "setblock", false, true);
        let sb_pos = b.add_argument(
            setblock,
            "pos",
            CommandArgumentParserWire::Singleton(PARSER_BLOCK_POS),
            false,
            None,
        );
        let sb_block = b.add_argument(
            sb_pos,
            "block",
            CommandArgumentParserWire::Singleton(PARSER_BLOCK_STATE),
            true,
            None,
        );
        for mode in ["replace", "destroy", "keep"] {
            b.add_literal(sb_block, mode, true, false);
        }

        // /fill <from> <to> <block> [replace|destroy|keep|outline|hollow]
        let fill = b.add_literal(root, "fill", false, true);
        let fill_from = b.add_argument(
            fill,
            "from",
            CommandArgumentParserWire::Singleton(PARSER_BLOCK_POS),
            false,
            None,
        );
        let fill_to = b.add_argument(
            fill_from,
            "to",
            CommandArgumentParserWire::Singleton(PARSER_BLOCK_POS),
            false,
            None,
        );
        let fill_block = b.add_argument(
            fill_to,
            "block",
            CommandArgumentParserWire::Singleton(PARSER_BLOCK_STATE),
            true,
            None,
        );
        for mode in ["replace", "destroy", "keep", "outline", "hollow"] {
            b.add_literal(fill_block, mode, true, false);
        }

        // /experience (+ /xp)
        let experience = b.add_literal(root, "experience", false, true);
        for (action, min_amt) in [("add", None), ("set", Some(0))] {
            let act_node = b.add_literal(experience, action, false, false);
            let target_node = b.add_argument(
                act_node,
                "target",
                CommandArgumentParserWire::Entity {
                    flags: ENTITY_FLAGS_PLAYERS,
                },
                false,
                None,
            );
            let amt_node = b.add_argument(
                target_node,
                "amount",
                CommandArgumentParserWire::Integer {
                    min: min_amt,
                    max: None,
                },
                true,
                None,
            );
            b.add_literal(amt_node, "points", true, false);
            b.add_literal(amt_node, "levels", true, false);
        }
        let xp_query = b.add_literal(experience, "query", false, false);
        let xp_query_target = b.add_argument(
            xp_query,
            "target",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_SINGLE_PLAYER,
            },
            false,
            None,
        );
        b.add_literal(xp_query_target, "points", true, false);
        b.add_literal(xp_query_target, "levels", true, false);
        b.add_redirect_literal(root, "xp", experience, true);

        // /difficulty [peaceful|easy|normal|hard]
        let difficulty = b.add_literal(root, "difficulty", true, true);
        for level in ["peaceful", "easy", "normal", "hard"] {
            b.add_literal(difficulty, level, true, false);
        }

        // /say <message>
        let say = b.add_literal(root, "say", false, true);
        b.add_argument(
            say,
            "message",
            CommandArgumentParserWire::Singleton(PARSER_MESSAGE),
            true,
            None,
        );

        // /spawnpoint [targets] [pos]
        let spawnpoint = b.add_literal(root, "spawnpoint", true, true);
        let sp_targets = b.add_argument(
            spawnpoint,
            "targets",
            CommandArgumentParserWire::Entity {
                flags: ENTITY_FLAGS_PLAYERS,
            },
            true,
            None,
        );
        b.add_argument(
            sp_targets,
            "pos",
            CommandArgumentParserWire::Singleton(PARSER_BLOCK_POS),
            true,
            None,
        );

        // /setworldspawn [pos]
        let setworldspawn = b.add_literal(root, "setworldspawn", true, true);
        b.add_argument(
            setworldspawn,
            "pos",
            CommandArgumentParserWire::Singleton(PARSER_BLOCK_POS),
            true,
            None,
        );
    }

    multiplayer::build(&mut b, permission_level);
    ClientboundMultiplayer::Commands {
        entries: b.entries,
        root_index: 0,
    }
}

const PUBLIC_COMMANDS: &[&str] = &["help", "list", "msg", "seed", "tell", "w"];

const ALL_COMMANDS: &[&str] = &[
    "clear",
    "difficulty",
    "effect",
    "experience",
    "fill",
    "gamemode",
    "gamerule",
    "give",
    "help",
    "kill",
    "list",
    "locate",
    "msg",
    "say",
    "schedule",
    "seed",
    "setblock",
    "setworldspawn",
    "spawnpoint",
    "summon",
    "teleport",
    "tell",
    "time",
    "tp",
    "w",
    "weather",
    "xp",
];

const SELECTORS: &[&str] = &["@a", "@e", "@p", "@r", "@s"];

const COMMON_ITEMS: &[&str] = &[
    "minecraft:apple",
    "minecraft:arrow",
    "minecraft:bread",
    "minecraft:chest",
    "minecraft:cobblestone",
    "minecraft:diamond",
    "minecraft:diamond_pickaxe",
    "minecraft:diamond_sword",
    "minecraft:dirt",
    "minecraft:glass",
    "minecraft:golden_apple",
    "minecraft:iron_ingot",
    "minecraft:oak_log",
    "minecraft:oak_planks",
    "minecraft:stone",
    "minecraft:torch",
    "minecraft:water_bucket",
];

const COMMON_BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:bedrock",
    "minecraft:chest",
    "minecraft:cobblestone",
    "minecraft:dirt",
    "minecraft:glass",
    "minecraft:grass_block",
    "minecraft:lava",
    "minecraft:oak_log",
    "minecraft:oak_planks",
    "minecraft:sand",
    "minecraft:stone",
    "minecraft:torch",
    "minecraft:water",
];

const COMMON_ENTITIES: &[&str] = &[
    "minecraft:armor_stand",
    "minecraft:chicken",
    "minecraft:cow",
    "minecraft:creeper",
    "minecraft:enderman",
    "minecraft:iron_golem",
    "minecraft:lightning_bolt",
    "minecraft:pig",
    "minecraft:sheep",
    "minecraft:skeleton",
    "minecraft:spider",
    "minecraft:tnt",
    "minecraft:villager",
    "minecraft:zombie",
];

const COMMON_EFFECTS: &[&str] = &[
    "minecraft:fire_resistance",
    "minecraft:haste",
    "minecraft:health_boost",
    "minecraft:invisibility",
    "minecraft:jump_boost",
    "minecraft:night_vision",
    "minecraft:regeneration",
    "minecraft:resistance",
    "minecraft:slowness",
    "minecraft:speed",
    "minecraft:strength",
    "minecraft:water_breathing",
];

const COMMON_BIOMES: &[&str] = &[
    "minecraft:desert",
    "minecraft:forest",
    "minecraft:jungle",
    "minecraft:nether_wastes",
    "minecraft:ocean",
    "minecraft:plains",
    "minecraft:savanna",
    "minecraft:snowy_plains",
    "minecraft:swamp",
    "minecraft:taiga",
    "minecraft:the_end",
];

const COMMON_STRUCTURES: &[&str] = &[
    "minecraft:ancient_city",
    "minecraft:fortress",
    "minecraft:mansion",
    "minecraft:mineshaft",
    "minecraft:monument",
    "minecraft:ruined_portal",
    "minecraft:stronghold",
    "minecraft:trial_chambers",
    "minecraft:village_plains",
];

pub fn permitted_commands(permission_level: u8) -> Vec<&'static str> {
    let mut names = if permission_level >= 2 {
        ALL_COMMANDS
    } else {
        PUBLIC_COMMANDS
    }
    .to_vec();
    names.extend(multiplayer::roots(permission_level));
    names.sort_unstable();
    names.dedup();
    names
}

fn collect_prefix_matches(candidates: &[&str], prefix: &str) -> Vec<CommandSuggestionEntryWire> {
    let lower_prefix = prefix.to_ascii_lowercase();
    let mut out = Vec::new();
    for &cand in candidates {
        let matches = cand.to_ascii_lowercase().starts_with(&lower_prefix)
            || cand
                .strip_prefix("minecraft:")
                .is_some_and(|short| short.to_ascii_lowercase().starts_with(&lower_prefix));
        if matches {
            out.push(CommandSuggestionEntryWire {
                text: cand.to_owned(),
                tooltip: None,
            });
        }
    }
    out
}

fn collect_player_matches(
    online_players: &[&str],
    prefix: &str,
) -> Vec<CommandSuggestionEntryWire> {
    if prefix.starts_with('@') {
        collect_prefix_matches(SELECTORS, prefix)
    } else {
        collect_prefix_matches(online_players, prefix)
    }
}

/// Computes command tab-completion suggestions `(start, length, entries)` for `input`.
pub fn suggest_command(
    input: &str,
    online_players: &[&str],
    gamerule_names: &[&str],
    permission_level: u8,
) -> (i32, i32, Vec<CommandSuggestionEntryWire>) {
    let len = input.len();
    let ends_with_ws = input
        .bytes()
        .last()
        .is_some_and(|b| b.is_ascii_whitespace());

    let lead_ws = input.len() - input.trim_start().len();
    let has_slash = input[lead_ws..].starts_with('/');
    let cmd_start = lead_ws + usize::from(has_slash);
    let body = &input[cmd_start..];

    let tokens = tokenize_command(body).unwrap_or_default();

    // Still typing the command name (or empty / just "/").
    if tokens.is_empty() || (tokens.len() == 1 && !ends_with_ws) {
        let prefix = tokens.first().map_or("", |t| t.value.as_str());
        let start = cmd_start;
        let span_len = len.saturating_sub(start);
        let suggestions = collect_prefix_matches(&permitted_commands(permission_level), prefix);
        return (start as i32, span_len as i32, suggestions);
    }

    let cmd = tokens[0].value.to_ascii_lowercase();
    let permitted = permitted_commands(permission_level);
    if !permitted.contains(&cmd.as_str()) {
        let start = if ends_with_ws {
            len
        } else {
            cmd_start + tokens[tokens.len() - 1].start
        };
        return (start as i32, len.saturating_sub(start) as i32, Vec::new());
    }

    let (arg_idx, prefix, start) = if ends_with_ws {
        (tokens.len() - 1, "", len)
    } else {
        let last = &tokens[tokens.len() - 1];
        (
            tokens.len() - 2,
            last.value.as_str(),
            cmd_start + last.start,
        )
    };
    let span_len = len.saturating_sub(start);

    let completed_args: Vec<&str> = tokens[1..tokens.len() - usize::from(!ends_with_ws)]
        .iter()
        .map(|t| t.value.as_str())
        .collect();

    let suggestions = match (cmd.as_str(), arg_idx) {
        (name, _) if multiplayer::roots(permission_level).any(|root| root == name) => {
            multiplayer::suggestions(name, &completed_args, prefix, online_players)
        }
        ("help", 0) => collect_prefix_matches(&permitted, prefix),
        ("list", 0) => collect_prefix_matches(&["uuids"], prefix),
        ("tell" | "msg" | "w", 0) => collect_player_matches(online_players, prefix),
        ("schedule", 0) => collect_prefix_matches(&["clear", "function"], prefix),
        ("time", 0) => collect_prefix_matches(&["query", "set", "add", "freeze", "resume"], prefix),
        ("time", 1)
            if completed_args
                .first()
                .is_some_and(|a| a.eq_ignore_ascii_case("query")) =>
        {
            collect_prefix_matches(&["daytime", "gametime", "day"], prefix)
        }
        ("time", 1)
            if completed_args
                .first()
                .is_some_and(|a| a.eq_ignore_ascii_case("set")) =>
        {
            collect_prefix_matches(&["day", "noon", "night", "midnight", "sunrise"], prefix)
        }
        ("gamemode", 0) => {
            collect_prefix_matches(&["survival", "creative", "adventure", "spectator"], prefix)
        }
        ("gamemode", 1) => collect_player_matches(online_players, prefix),
        ("teleport" | "tp", 0) => collect_player_matches(online_players, prefix),
        ("teleport" | "tp", 1) => collect_player_matches(online_players, prefix),
        ("give", 0) => collect_player_matches(online_players, prefix),
        ("give", 1) => collect_prefix_matches(COMMON_ITEMS, prefix),
        ("clear", 0) => collect_player_matches(online_players, prefix),
        ("clear", 1) => collect_prefix_matches(COMMON_ITEMS, prefix),
        ("locate", 0) => collect_prefix_matches(&["structure", "biome"], prefix),
        ("locate", 1)
            if completed_args
                .first()
                .is_some_and(|a| a.eq_ignore_ascii_case("structure")) =>
        {
            collect_prefix_matches(COMMON_STRUCTURES, prefix)
        }
        ("locate", 1)
            if completed_args
                .first()
                .is_some_and(|a| a.eq_ignore_ascii_case("biome")) =>
        {
            collect_prefix_matches(COMMON_BIOMES, prefix)
        }
        ("weather", 0) => collect_prefix_matches(&["clear", "rain", "thunder"], prefix),
        ("gamerule", 0) => collect_prefix_matches(gamerule_names, prefix),
        ("gamerule", 1) => collect_prefix_matches(&["true", "false"], prefix),
        ("kill", 0) => collect_player_matches(online_players, prefix),
        ("effect", 0) => collect_prefix_matches(&["give", "clear"], prefix),
        ("effect", 1) => collect_player_matches(online_players, prefix),
        ("effect", 2) => collect_prefix_matches(COMMON_EFFECTS, prefix),
        ("effect", 3)
            if completed_args
                .first()
                .is_some_and(|a| a.eq_ignore_ascii_case("give")) =>
        {
            collect_prefix_matches(&["infinite"], prefix)
        }
        ("effect", 5)
            if completed_args
                .first()
                .is_some_and(|a| a.eq_ignore_ascii_case("give")) =>
        {
            collect_prefix_matches(&["true", "false"], prefix)
        }
        ("summon", 0) => collect_prefix_matches(COMMON_ENTITIES, prefix),
        ("setblock", 3) => collect_prefix_matches(COMMON_BLOCKS, prefix),
        ("setblock", 4) => collect_prefix_matches(&["replace", "destroy", "keep"], prefix),
        ("fill", 6) => collect_prefix_matches(COMMON_BLOCKS, prefix),
        ("fill", 7) => {
            collect_prefix_matches(&["replace", "destroy", "keep", "outline", "hollow"], prefix)
        }
        ("experience" | "xp", 0) => collect_prefix_matches(&["add", "set", "query"], prefix),
        ("experience" | "xp", 1) => collect_player_matches(online_players, prefix),
        ("experience" | "xp", 2)
            if completed_args
                .first()
                .is_some_and(|a| a.eq_ignore_ascii_case("query")) =>
        {
            collect_prefix_matches(&["points", "levels"], prefix)
        }
        ("experience" | "xp", 3)
            if completed_args.first().is_some_and(|a| {
                a.eq_ignore_ascii_case("add") || a.eq_ignore_ascii_case("set")
            }) =>
        {
            collect_prefix_matches(&["points", "levels"], prefix)
        }
        ("difficulty", 0) => {
            collect_prefix_matches(&["peaceful", "easy", "normal", "hard"], prefix)
        }
        ("spawnpoint", 0) => collect_player_matches(online_players, prefix),
        _ => Vec::new(),
    };

    (start as i32, span_len as i32, suggestions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_java::multiplayer_packets::{decode_clientbound, encode_clientbound};
    use std::collections::HashSet;

    #[test]
    fn coord_arg_resolve_handles_absolute_and_relative() {
        let abs = CoordArg::absolute(42.5);
        let rel = CoordArg::relative(-3.5);
        assert_eq!(abs.resolve(100.0), 42.5);
        assert_eq!(rel.resolve(100.0), 96.5);
    }

    #[test]
    fn parse_help_and_list_and_seed() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/help")?,
            ParsedCommand::Help { command: None }
        );
        assert_eq!(
            parse_command("help \"time set\"")?,
            ParsedCommand::Help {
                command: Some("time set".to_owned())
            }
        );
        assert_eq!(
            parse_command("/list")?,
            ParsedCommand::List { uuids: false }
        );
        assert_eq!(
            parse_command("/list uuids")?,
            ParsedCommand::List { uuids: true }
        );
        assert_eq!(parse_command("/seed")?, ParsedCommand::Seed);
        Ok(())
    }

    #[test]
    fn parse_schedule_variants() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/schedule function #demo:tasks 2s append")?,
            ParsedCommand::Schedule {
                name: "#demo:tasks".into(),
                delay: Some(40),
                replace: false
            }
        );
        assert_eq!(
            parse_command("/schedule clear demo:reset")?,
            ParsedCommand::Schedule {
                name: "demo:reset".into(),
                delay: None,
                replace: false
            }
        );
        for invalid in [
            "schedule function a 0t",
            "schedule function a -2",
            "schedule function a 1t extra",
            "schedule clear a b",
        ] {
            assert!(parse_command(invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn parse_time_variants() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/time query daytime")?,
            ParsedCommand::Time(TimeSubcommand::Query(TimeQueryKind::DayTime))
        );
        assert_eq!(
            parse_command("/time query gametime")?,
            ParsedCommand::Time(TimeSubcommand::Query(TimeQueryKind::GameTime))
        );
        assert_eq!(
            parse_command("/time query day")?,
            ParsedCommand::Time(TimeSubcommand::Query(TimeQueryKind::Day))
        );
        assert_eq!(
            parse_command("/time set 6000")?,
            ParsedCommand::Time(TimeSubcommand::Set(6000))
        );
        assert_eq!(
            parse_command("/time set noon")?,
            ParsedCommand::Time(TimeSubcommand::Set(6000))
        );
        assert_eq!(
            parse_command("/time add 2d")?,
            ParsedCommand::Time(TimeSubcommand::Add(48_000))
        );
        assert_eq!(
            parse_command("/time freeze")?,
            ParsedCommand::Time(TimeSubcommand::Freeze)
        );
        assert_eq!(
            parse_command("/time resume")?,
            ParsedCommand::Time(TimeSubcommand::Resume)
        );
        Ok(())
    }

    #[test]
    fn parse_gamemode_and_difficulty() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/gamemode survival")?,
            ParsedCommand::GameMode {
                mode: 0,
                target: None
            }
        );
        assert_eq!(
            parse_command("/gamemode 1 Steve")?,
            ParsedCommand::GameMode {
                mode: 1,
                target: Some("Steve".to_owned())
            }
        );
        assert_eq!(
            parse_command("gamemode adventure \"Player One\"")?,
            ParsedCommand::GameMode {
                mode: 2,
                target: Some("Player One".to_owned())
            }
        );
        assert_eq!(
            parse_command("/gamemode 3")?,
            ParsedCommand::GameMode {
                mode: 3,
                target: None
            }
        );
        assert_eq!(
            parse_command("/difficulty")?,
            ParsedCommand::Difficulty { level: None }
        );
        assert_eq!(
            parse_command("/difficulty hard")?,
            ParsedCommand::Difficulty { level: Some(3) }
        );
        Ok(())
    }

    #[test]
    fn parse_teleport_and_alias_tp() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/tp Alex")?,
            ParsedCommand::Teleport(TeleportSpec::Entity {
                source: None,
                dest: "Alex".to_owned()
            })
        );
        assert_eq!(
            parse_command("/teleport Steve Alex")?,
            ParsedCommand::Teleport(TeleportSpec::Entity {
                source: Some("Steve".to_owned()),
                dest: "Alex".to_owned()
            })
        );
        assert_eq!(
            parse_command("/tp ~ 64 ~-10")?,
            ParsedCommand::Teleport(TeleportSpec::Coords {
                target: None,
                x: CoordArg::relative(0.0),
                y: CoordArg::absolute(64.0),
                z: CoordArg::relative(-10.0),
                yaw: None,
                pitch: None,
            })
        );
        assert_eq!(
            parse_command("/tp Steve 10 70 -20 90 15")?,
            ParsedCommand::Teleport(TeleportSpec::Coords {
                target: Some("Steve".to_owned()),
                x: CoordArg::absolute(10.0),
                y: CoordArg::absolute(70.0),
                z: CoordArg::absolute(-20.0),
                yaw: Some(90.0),
                pitch: Some(15.0),
            })
        );
        Ok(())
    }

    #[test]
    fn parse_give_and_clear() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/give Steve minecraft:diamond")?,
            ParsedCommand::Give {
                target: "Steve".to_owned(),
                item: "minecraft:diamond".to_owned(),
                count: 1,
            }
        );
        assert_eq!(
            parse_command("/give Steve minecraft:stone 99999")?,
            ParsedCommand::Give {
                target: "Steve".to_owned(),
                item: "minecraft:stone".to_owned(),
                count: 6400,
            }
        );
        assert_eq!(
            parse_command("/give Steve minecraft:stone -5")?,
            ParsedCommand::Give {
                target: "Steve".to_owned(),
                item: "minecraft:stone".to_owned(),
                count: 1,
            }
        );
        assert_eq!(
            parse_command("/clear")?,
            ParsedCommand::Clear {
                target: None,
                item: None,
                max_count: None,
            }
        );
        assert_eq!(
            parse_command("/clear Steve minecraft:dirt 32")?,
            ParsedCommand::Clear {
                target: Some("Steve".to_owned()),
                item: Some("minecraft:dirt".to_owned()),
                max_count: Some(32),
            }
        );
        Ok(())
    }

    #[test]
    fn parse_locate_weather_gamerule_kill() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/locate structure minecraft:village_plains")?,
            ParsedCommand::Locate {
                kind: LocateKind::Structure,
                id: "minecraft:village_plains".to_owned(),
            }
        );
        assert_eq!(
            parse_command("/locate biome minecraft:plains")?,
            ParsedCommand::Locate {
                kind: LocateKind::Biome,
                id: "minecraft:plains".to_owned(),
            }
        );
        assert_eq!(
            parse_command("/weather thunder 300")?,
            ParsedCommand::Weather {
                mode: WeatherMode::Thunder,
                duration_seconds: Some(300),
            }
        );
        assert_eq!(
            parse_command("/gamerule keepInventory")?,
            ParsedCommand::GameRule {
                rule: "keepInventory".to_owned(),
                value: None,
            }
        );
        assert_eq!(
            parse_command("/gamerule keepInventory true")?,
            ParsedCommand::GameRule {
                rule: "keepInventory".to_owned(),
                value: Some("true".to_owned()),
            }
        );
        assert_eq!(
            parse_command("/kill")?,
            ParsedCommand::Kill { target: None }
        );
        assert_eq!(
            parse_command("/kill @e")?,
            ParsedCommand::Kill {
                target: Some("@e".to_owned())
            }
        );
        Ok(())
    }

    #[test]
    fn parse_effect_and_summon() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/effect give Steve minecraft:speed 60 2 true")?,
            ParsedCommand::Effect(EffectSubcommand::Give {
                target: "Steve".to_owned(),
                effect: "minecraft:speed".to_owned(),
                seconds: Some(60),
                amplifier: 2,
                hide_particles: true,
            })
        );
        assert_eq!(
            parse_command("/effect give Steve minecraft:night_vision infinite")?,
            ParsedCommand::Effect(EffectSubcommand::Give {
                target: "Steve".to_owned(),
                effect: "minecraft:night_vision".to_owned(),
                seconds: Some(-1),
                amplifier: 0,
                hide_particles: false,
            })
        );
        assert_eq!(
            parse_command("/effect clear Steve minecraft:speed")?,
            ParsedCommand::Effect(EffectSubcommand::Clear {
                target: "Steve".to_owned(),
                effect: Some("minecraft:speed".to_owned()),
            })
        );
        assert_eq!(
            parse_command("/summon minecraft:pig")?,
            ParsedCommand::Summon {
                entity: "minecraft:pig".to_owned(),
                x: None,
                y: None,
                z: None,
            }
        );
        assert_eq!(
            parse_command("/summon minecraft:zombie ~1 64 ~-2")?,
            ParsedCommand::Summon {
                entity: "minecraft:zombie".to_owned(),
                x: Some(CoordArg::relative(1.0)),
                y: Some(CoordArg::absolute(64.0)),
                z: Some(CoordArg::relative(-2.0)),
            }
        );
        Ok(())
    }

    #[test]
    fn parse_setblock_and_fill() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/setblock ~ 64 ~ minecraft:stone destroy")?,
            ParsedCommand::SetBlock {
                x: CoordArg::relative(0.0),
                y: CoordArg::absolute(64.0),
                z: CoordArg::relative(0.0),
                block: "minecraft:stone".to_owned(),
                mode: SetBlockMode::Destroy,
            }
        );
        assert_eq!(
            parse_command("/fill 0 60 0 ~5 ~3 ~5 minecraft:glass hollow")?,
            ParsedCommand::Fill {
                x1: CoordArg::absolute(0.0),
                y1: CoordArg::absolute(60.0),
                z1: CoordArg::absolute(0.0),
                x2: CoordArg::relative(5.0),
                y2: CoordArg::relative(3.0),
                z2: CoordArg::relative(5.0),
                block: "minecraft:glass".to_owned(),
                mode: FillMode::Hollow,
            }
        );
        Ok(())
    }

    #[test]
    fn parse_experience_say_tell_and_spawns() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/xp add Steve 50 levels")?,
            ParsedCommand::Experience {
                action: XpAction::Add,
                target: "Steve".to_owned(),
                amount: 50,
                unit: XpUnit::Levels,
            }
        );
        assert_eq!(
            parse_command("/experience set Steve 10")?,
            ParsedCommand::Experience {
                action: XpAction::Set,
                target: "Steve".to_owned(),
                amount: 10,
                unit: XpUnit::Points,
            }
        );
        assert_eq!(
            parse_command("/xp query Steve points")?,
            ParsedCommand::Experience {
                action: XpAction::Query,
                target: "Steve".to_owned(),
                amount: 0,
                unit: XpUnit::Points,
            }
        );
        assert_eq!(
            parse_command("/say Hello, world!")?,
            ParsedCommand::Say {
                message: "Hello, world!".to_owned(),
            }
        );
        for alias in ["/tell", "/msg", "/w"] {
            let cmd = format!("{alias} \"Player 1\" meet at spawn");
            assert_eq!(
                parse_command(&cmd)?,
                ParsedCommand::Tell {
                    target: "Player 1".to_owned(),
                    message: "meet at spawn".to_owned(),
                }
            );
        }
        assert_eq!(
            parse_command("/spawnpoint Steve ~ 70 ~")?,
            ParsedCommand::SpawnPoint {
                target: Some("Steve".to_owned()),
                x: Some(CoordArg::relative(0.0)),
                y: Some(CoordArg::absolute(70.0)),
                z: Some(CoordArg::relative(0.0)),
            }
        );
        assert_eq!(
            parse_command("/setworldspawn 100 64 -50")?,
            ParsedCommand::SetWorldSpawn {
                x: Some(CoordArg::absolute(100.0)),
                y: Some(CoordArg::absolute(64.0)),
                z: Some(CoordArg::absolute(-50.0)),
            }
        );
        Ok(())
    }

    #[test]
    fn parse_errors_rejected_cleanly() {
        assert_eq!(parse_command(""), Err(CommandParseError::EmptyInput));
        assert_eq!(parse_command("   /  "), Err(CommandParseError::EmptyInput));
        assert_eq!(
            parse_command("/give \"unclosed diamond"),
            Err(CommandParseError::UnterminatedQuote)
        );
        assert!(matches!(
            parse_command("/nonexistent"),
            Err(CommandParseError::UnknownCommand(_))
        ));
        assert!(matches!(
            parse_command("/list foo"),
            Err(CommandParseError::InvalidArgument { .. })
        ));
        assert!(matches!(
            parse_command("/time set -5"),
            Err(CommandParseError::InvalidNumber { .. })
        ));
        assert!(matches!(
            parse_command("/gamemode invalid"),
            Err(CommandParseError::InvalidArgument { .. })
        ));
        assert!(matches!(
            parse_command("/tp ~abc 64 0"),
            Err(CommandParseError::InvalidCoordinate { .. })
        ));
        assert!(matches!(
            parse_command("/tp ~10"),
            Err(CommandParseError::InvalidArgument { .. })
        ));
        assert!(matches!(
            parse_command("/clear Steve stone -1"),
            Err(CommandParseError::InvalidNumber { .. })
        ));
        assert!(matches!(
            parse_command("/weather rain 0"),
            Err(CommandParseError::InvalidNumber { .. })
        ));
        assert!(matches!(
            parse_command("/effect give Steve speed 10 300"),
            Err(CommandParseError::InvalidNumber { .. })
        ));
        assert!(matches!(
            parse_command("/setblock 0 64 0 stone invalid"),
            Err(CommandParseError::InvalidArgument { .. })
        ));
        assert!(matches!(
            parse_command("/fill 0 0 0 1 1 1 stone invalid"),
            Err(CommandParseError::InvalidArgument { .. })
        ));
        assert!(matches!(
            parse_command("/xp set Steve -1"),
            Err(CommandParseError::InvalidNumber { .. })
        ));
        assert!(matches!(
            parse_command("/seed extra"),
            Err(CommandParseError::UnexpectedArgument(_))
        ));
        assert!(matches!(
            parse_command("/say"),
            Err(CommandParseError::MissingArgument(_))
        ));
        assert!(matches!(
            parse_command("/tell Steve"),
            Err(CommandParseError::MissingArgument(_))
        ));
        assert!(matches!(
            parse_command("/setworldspawn 10 20"),
            Err(CommandParseError::MissingArgument(_))
        ));
    }

    #[test]
    fn parse_additional_edge_cases() -> Result<(), CommandParseError> {
        assert_eq!(
            parse_command("/effect clear")?,
            ParsedCommand::Effect(EffectSubcommand::Clear {
                target: "@s".to_owned(),
                effect: None,
            })
        );
        assert_eq!(
            parse_command("/xp add Steve -10 points")?,
            ParsedCommand::Experience {
                action: XpAction::Add,
                target: "Steve".to_owned(),
                amount: -10,
                unit: XpUnit::Points,
            }
        );
        assert_eq!(
            parse_command("/spawnpoint 10 64 20")?,
            ParsedCommand::SpawnPoint {
                target: None,
                x: Some(CoordArg::absolute(10.0)),
                y: Some(CoordArg::absolute(64.0)),
                z: Some(CoordArg::absolute(20.0)),
            }
        );
        assert_eq!(
            parse_command("/setworldspawn")?,
            ParsedCommand::SetWorldSpawn {
                x: None,
                y: None,
                z: None,
            }
        );
        assert_eq!(
            parse_command("/weather clear 60s")?,
            ParsedCommand::Weather {
                mode: WeatherMode::Clear,
                duration_seconds: Some(60),
            }
        );
        assert_eq!(
            parse_command("/time add -100")?,
            ParsedCommand::Time(TimeSubcommand::Add(-100))
        );
        Ok(())
    }

    fn verify_commands_dag_and_roundtrip(permission_level: u8) -> Result<(), String> {
        let pkt = build_commands_packet(permission_level);
        let bytes =
            encode_clientbound(&pkt).map_err(|err| format!("encode_clientbound: {err:?}"))?;
        let decoded = decode_clientbound(pkt.id(), &bytes)
            .map_err(|err| format!("decode_clientbound: {err:?}"))?;
        assert_eq!(decoded, pkt);

        let ClientboundMultiplayer::Commands {
            entries,
            root_index,
        } = decoded
        else {
            return Err("expected Commands packet".to_owned());
        };
        assert_eq!(root_index, 0);

        // Verify Brigadier ClientboundCommandsPacket::validateEntries invariants:
        // 1. No out-of-range indices and iterative resolution of redirects & children succeeds.
        let n = entries.len();
        for entry in &entries {
            if let Some(redir) = entry.redirect {
                assert!((0..n as i32).contains(&redir));
            }
            for &child in &entry.children {
                assert!((0..n as i32).contains(&child));
            }
        }
        let mut unbuilt: HashSet<i32> = (0..n as i32).collect();
        while !unbuilt.is_empty() {
            let before = unbuilt.len();
            let next: HashSet<i32> = unbuilt
                .iter()
                .copied()
                .filter(|&idx| {
                    let e = &entries[idx as usize];
                    e.redirect.is_some_and(|r| unbuilt.contains(&r))
                })
                .collect();
            unbuilt = next;
            assert!(
                unbuilt.len() < before,
                "redirect cycle detected in command graph"
            );
        }

        let mut unresolved: HashSet<i32> = (0..n as i32).collect();
        while !unresolved.is_empty() {
            let before = unresolved.len();
            let next: HashSet<i32> = unresolved
                .iter()
                .copied()
                .filter(|&idx| {
                    entries[idx as usize]
                        .children
                        .iter()
                        .any(|c| unresolved.contains(c))
                })
                .collect();
            unresolved = next;
            assert!(
                unresolved.len() < before,
                "child cycle detected in command graph"
            );
        }
        Ok(())
    }

    #[test]
    fn commands_packet_roundtrip_and_permission_gating() -> Result<(), String> {
        verify_commands_dag_and_roundtrip(0)?;
        verify_commands_dag_and_roundtrip(2)?;

        let non_op = build_commands_packet(0);
        let ClientboundMultiplayer::Commands { entries, .. } = non_op else {
            return Err("expected Commands packet".to_owned());
        };
        let non_op_root_names: HashSet<String> = entries[0]
            .children
            .iter()
            .filter_map(|&idx| match &entries[idx as usize].stub {
                CommandNodeStubWire::Literal { name } => Some(name.clone()),
                _ => None,
            })
            .collect();
        for expected in ["help", "list", "tell", "msg", "w", "seed"] {
            assert!(
                non_op_root_names.contains(expected),
                "missing non-op command {expected}"
            );
        }
        assert!(!non_op_root_names.contains("gamemode"));
        assert!(!non_op_root_names.contains("tp"));
        assert!(!non_op_root_names.contains("fill"));

        let op = build_commands_packet(4);
        let ClientboundMultiplayer::Commands {
            entries: op_entries,
            ..
        } = op
        else {
            return Err("expected Commands packet".to_owned());
        };
        let op_root_names: HashSet<String> = op_entries[0]
            .children
            .iter()
            .filter_map(|&idx| match &op_entries[idx as usize].stub {
                CommandNodeStubWire::Literal { name } => Some(name.clone()),
                _ => None,
            })
            .collect();
        for expected in [
            "help",
            "list",
            "time",
            "gamemode",
            "teleport",
            "tp",
            "give",
            "clear",
            "seed",
            "locate",
            "weather",
            "gamerule",
            "kill",
            "effect",
            "summon",
            "setblock",
            "fill",
            "experience",
            "xp",
            "difficulty",
            "say",
            "tell",
            "msg",
            "w",
            "spawnpoint",
            "setworldspawn",
        ] {
            assert!(
                op_root_names.contains(expected),
                "missing op command {expected}"
            );
        }
        Ok(())
    }

    #[test]
    fn command_suggestions_filter_by_prefix_and_permissions() {
        let players = ["Alice", "Bob"];
        let gamerules = ["doDaylightCycle", "doWeatherCycle", "keepInventory"];

        // Non-op only sees public commands.
        let (start, len, sugs) = suggest_command("/g", &players, &gamerules, 0);
        assert_eq!((start, len), (1, 1));
        assert!(sugs.is_empty());

        let (start, len, sugs) = suggest_command("/he", &players, &gamerules, 0);
        assert_eq!((start, len), (1, 2));
        assert_eq!(
            sugs,
            vec![CommandSuggestionEntryWire {
                text: "help".to_owned(),
                tooltip: None,
            }]
        );

        // Op sees op commands & sub-arguments.
        let (start, len, sugs) = suggest_command("/g", &players, &gamerules, 2);
        assert_eq!((start, len), (1, 1));
        let texts: Vec<&str> = sugs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["gamemode", "gamerule", "give"]);

        let (start, len, sugs) = suggest_command("/gamerule do", &players, &gamerules, 2);
        assert_eq!((start, len), (10, 2));
        let texts: Vec<&str> = sugs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["doDaylightCycle", "doWeatherCycle"]);

        let (start, len, sugs) = suggest_command("/tell Al", &players, &gamerules, 0);
        assert_eq!((start, len), (6, 2));
        assert_eq!(
            sugs,
            vec![CommandSuggestionEntryWire {
                text: "Alice".to_owned(),
                tooltip: None,
            }]
        );

        let (start, len, sugs) = suggest_command("/time query ", &players, &gamerules, 2);
        assert_eq!((start, len), (12, 0));
        let texts: Vec<&str> = sugs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["daytime", "gametime", "day"]);

        // Selectors, item short-name matching, and subcommand argument completions.
        let (start, len, sugs) = suggest_command("/tp @", &players, &gamerules, 2);
        assert_eq!((start, len), (4, 1));
        assert!(sugs.iter().any(|s| s.text == "@s"));

        let (start, len, sugs) = suggest_command("/give Alice diam", &players, &gamerules, 2);
        assert_eq!((start, len), (12, 4));
        assert!(sugs.iter().any(|s| s.text == "minecraft:diamond"));

        let (_, _, sugs) = suggest_command("/locate biome pl", &players, &gamerules, 2);
        assert!(sugs.iter().any(|s| s.text == "minecraft:plains"));

        let (_, _, sugs) = suggest_command("/xp query Alice ", &players, &gamerules, 2);
        let texts: Vec<&str> = sugs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["points", "levels"]);

        let (_, _, sugs) = suggest_command(
            "/fill 0 0 0 1 1 1 minecraft:stone ",
            &players,
            &gamerules,
            2,
        );
        let texts: Vec<&str> = sugs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["replace", "destroy", "keep", "outline", "hollow"]
        );

        let (_, _, sugs) = suggest_command("/unknown ", &players, &gamerules, 2);
        assert!(sugs.is_empty());
    }
}
