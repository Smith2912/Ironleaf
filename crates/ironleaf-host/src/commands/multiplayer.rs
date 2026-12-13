//! Each complete path defines one executable endpoint. Shared prefixes become
//! one Brigadier node. The server parser and completions consume the same paths.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerCommand {
    pub name: String,
    pub args: Vec<String>,
    pub level: u8,
}
impl MultiplayerCommand {
    pub fn message(&self) -> Option<&str> {
        match self.name.as_str() {
            "me" | "teammsg" | "tm" => self.args.first().map(String::as_str),
            _ => None,
        }
    }
}

const PATHS: &[(u8, &str)] = &[
    (0, "me :message"),
    (0, "teammsg :message"),
    (0, "tm :message"),
    (2, "scoreboard objectives list"),
    (2, "scoreboard objectives add :objective dummy"),
    (2, "scoreboard objectives add :objective deathCount"),
    (2, "scoreboard objectives add :objective playerKillCount"),
    (2, "scoreboard objectives remove :objective"),
    (2, "scoreboard objectives setdisplay :slot"),
    (2, "scoreboard objectives setdisplay :slot :objective"),
    (2, "scoreboard players list"),
    (2, "scoreboard players list :owner"),
    (2, "scoreboard players get :owner :objective"),
    (2, "scoreboard players set :owner :objective :score"),
    (2, "scoreboard players add :owner :objective :amount"),
    (2, "scoreboard players remove :owner :objective :amount"),
    (2, "scoreboard players reset :owner"),
    (2, "scoreboard players reset :owner :objective"),
    (2, "team list"),
    (2, "team list :team"),
    (2, "team add :team"),
    (2, "team add :team :text"),
    (2, "team remove :team"),
    (2, "team empty :team"),
    (2, "team join :team"),
    (2, "team join :team :targets"),
    (2, "team leave :targets"),
    (2, "team modify :team friendlyFire :bool"),
    (2, "team modify :team seeFriendlyInvisibles :bool"),
    (2, "team modify :team color :color"),
    (2, "team modify :team prefix :text"),
    (2, "team modify :team suffix :text"),
    (2, "team modify :team displayName :text"),
    (2, "title :targets clear"),
    (2, "title :targets reset"),
    (2, "title :targets title :text"),
    (2, "title :targets subtitle :text"),
    (2, "title :targets actionbar :text"),
    (2, "title :targets times :fadeIn :stay :fadeOut"),
    (2, "tellraw :targets :text"),
    (2, "advancement grant :targets only :advancement"),
    (2, "advancement revoke :targets only :advancement"),
    (2, "advancement grant :targets everything"),
    (2, "advancement revoke :targets everything"),
    (2, "tag :targets list"),
    (2, "tag :targets add :tag"),
    (2, "tag :targets remove :tag"),
    (2, "particle :particle"),
    (2, "particle :particle :x :y :z"),
    (2, "spectate :player"),
    (2, "spectate :player :spectator"),
    (2, "rotate :targets :yaw :pitch"),
    (2, "playsound :sound :source :targets"),
    (2, "stopsound :targets"),
    (2, "stopsound :targets :source"),
    (2, "stopsound :targets :source :sound"),
    (2, "damage :player :damage"),
    (3, "kick :targets"),
    (3, "kick :targets :text"),
    (3, "op :targets"),
    (3, "deop :targets"),
    (4, "save-all"),
    (4, "save-all flush"),
];

fn parts(path: &str) -> (&str, &str) {
    path.split_once(' ').unwrap_or((path, ""))
}
pub(super) fn roots(level: u8) -> impl Iterator<Item = &'static str> {
    PATHS
        .iter()
        .filter(move |(min, _)| level >= *min)
        .map(|(_, path)| parts(path).0)
}

fn parser(arg: &str) -> CommandArgumentParserWire {
    use CommandArgumentParserWire as P;
    match arg {
        "targets" => P::Entity {
            flags: ENTITY_FLAGS_PLAYERS,
        },
        "player" | "spectator" => P::Entity {
            flags: ENTITY_FLAGS_SINGLE_PLAYER,
        },
        "owner" => P::ScoreHolder { flags: 1 },
        "score" => P::Integer {
            min: None,
            max: None,
        },
        "amount" | "fadeIn" | "stay" | "fadeOut" => P::Integer {
            min: Some(0),
            max: None,
        },
        "damage" => P::Float {
            min: Some(0.0),
            max: None,
        },
        "bool" => P::Singleton(PARSER_BOOL),
        "message" => P::Singleton(PARSER_MESSAGE),
        "text" => P::String {
            mode: STRING_GREEDY_PHRASE,
        },
        _ => P::String {
            mode: STRING_SINGLE_WORD,
        },
    }
}
pub(super) fn build(b: &mut CommandTreeBuilder, level: u8) {
    let mut nodes = BTreeMap::new();
    for &(min, path) in PATHS {
        if min > level {
            continue;
        }
        let mut parent = 0;
        for token in path.split_whitespace() {
            parent = *nodes.entry((parent, token)).or_insert_with(|| {
                if let Some(arg) = token.strip_prefix(':') {
                    b.add_argument(parent, arg, parser(arg), false, None)
                } else {
                    b.add_literal(parent, token, false, parent == 0 && min > 0)
                }
            });
        }
        b.entries[parent as usize].flags |= NODE_FLAG_EXECUTABLE;
    }
}

fn accepts(pattern: &str, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    match pattern {
        ":amount" | ":fadeIn" | ":stay" | ":fadeOut" => token.parse::<i32>().is_ok_and(|v| v >= 0),
        ":score" => token.parse::<i32>().is_ok(),
        ":bool" => matches!(token, "true" | "false"),
        ":damage" => token.parse::<f32>().is_ok_and(|v| v.is_finite() && v >= 0.),
        ":x" | ":y" | ":z" | ":yaw" | ":pitch" => parse_coord("coordinate", token).is_ok(),
        ":slot" => matches!(token, "sidebar" | "list" | "below_name"),
        ":text" | ":message" => true,
        _ if pattern.starts_with(':') => token.len() <= 128 && !token.chars().any(char::is_control),
        _ => pattern == token,
    }
}

pub(super) fn parse(name: &str, raw: &str) -> Result<ParsedCommand, CommandParseError> {
    for &(level, path) in PATHS {
        let (root, pattern) = parts(path);
        if root != name {
            continue;
        }
        let mut args = Vec::new();
        let mut rest = raw;
        let mut valid = true;
        for field in pattern.split_whitespace() {
            let token = if matches!(field, ":text" | ":message") {
                std::mem::take(&mut rest)
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let (value, tail) = rest.split_at(end);
                rest = tail.trim_start();
                value
            };
            if !accepts(field, token) {
                valid = false;
                break;
            }
            args.push(token.to_owned());
        }
        if valid && rest.is_empty() {
            return Ok(ParsedCommand::Multiplayer(MultiplayerCommand {
                name: name.into(),
                args,
                level,
            }));
        }
    }
    Err(CommandParseError::InvalidArgument {
        name: "arguments",
        value: raw.into(),
    })
}

pub(super) fn suggestions(
    name: &str,
    completed: &[&str],
    prefix: &str,
    players: &[&str],
) -> Vec<CommandSuggestionEntryWire> {
    let mut words = Vec::new();
    for &(_, path) in PATHS {
        let (root, pattern) = parts(path);
        if root != name {
            continue;
        }
        let mut fields = pattern.split_whitespace();
        if !completed
            .iter()
            .all(|arg| fields.next().is_some_and(|field| accepts(field, arg)))
        {
            continue;
        }
        match fields.next() {
            Some(":targets" | ":player" | ":owner" | ":spectator") => {
                words.extend_from_slice(players);
                words.extend_from_slice(SELECTORS);
            }
            Some(":bool") => words.extend(["true", "false"]),
            Some(":slot") => words.extend(["sidebar", "list", "below_name"]),
            Some(token) if !token.starts_with(':') => words.push(token),
            _ => {}
        }
    }
    words.sort_unstable();
    words.dedup();
    collect_prefix_matches(&words, prefix)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_path_parses_at_its_advertised_level() -> Result<(), CommandParseError> {
        for &(level, path) in PATHS {
            let input = path
                .split_whitespace()
                .map(|part| match part {
                    ":bool" => "true",
                    ":slot" => "sidebar",
                    ":text" | ":message" => "hello world",
                    ":targets" | ":owner" | ":player" | ":spectator" => "@s",
                    ":score" | ":amount" | ":fadeIn" | ":stay" | ":fadeOut" | ":damage"
                    | ":pitch" | ":yaw" | ":x" | ":y" | ":z" => "1",
                    arg => arg.trim_start_matches(':'),
                })
                .collect::<Vec<_>>()
                .join(" ");
            let parsed = parse_command(&input)?;
            assert!(
                matches!(parsed,ParsedCommand::Multiplayer(cmd) if cmd.level==level),
                "{input}"
            );
            let root = parts(path).0;
            assert!(permitted_commands(level).contains(&root));
            if level > 0 {
                assert!(!permitted_commands(level - 1).contains(&root));
            }
        }
        for input in [
            "title @a times -1 2 3",
            "scoreboard players add @a p -3",
            "team modify example friendlyFire yes",
            "damage Alex NaN",
            "save-all now",
            "rotate @s ~ inf",
        ] {
            assert!(parse_command(input).is_err(), "{input}");
        }
        let (_, _, matches) = suggest_command("/scoreboard objectives setdisplay si", &[], &[], 2);
        assert_eq!(matches.first().map(|v| v.text.as_str()), Some("sidebar"));
        Ok(())
    }
}
