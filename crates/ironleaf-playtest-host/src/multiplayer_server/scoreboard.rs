//! Shared, bounded scoreboard. Joining players receive definitions before references.
use super::*;
use multiplayer_packets::{
    ClientboundMultiplayer as Packet, ObjectiveOperationWire as Objective, ObjectiveRenderTypeWire,
    TeamCollisionRuleWire, TeamOperationWire as TeamEvent, TeamParametersWire, TeamVisibilityWire,
};
fn literal(text: &str) -> NbtTextComponent {
    NbtTextComponent::literal(text)
}

#[derive(Default)]
pub(super) struct Scoreboard {
    objectives: BTreeMap<String, String>,
    scores: BTreeMap<(String, String), i32>,
    displays: BTreeMap<i32, String>,
    teams: BTreeMap<String, Team>,
}
struct Team {
    params: TeamParametersWire,
    members: BTreeSet<String>,
}
const COLORS: [&str; 16] = [
    "black",
    "dark_blue",
    "dark_green",
    "dark_aqua",
    "dark_red",
    "dark_purple",
    "gold",
    "gray",
    "dark_gray",
    "blue",
    "green",
    "aqua",
    "red",
    "light_purple",
    "yellow",
    "white",
];

fn objective(name: &str) -> Packet {
    Packet::SetObjective {
        objective_name: name.into(),
        operation: Objective::Add {
            display_name: literal(name),
            render_type: ObjectiveRenderTypeWire::Integer,
            number_format: None,
        },
    }
}
fn score(owner: &str, name: &str, value: i32) -> Packet {
    Packet::SetScore {
        owner: owner.into(),
        objective_name: name.into(),
        score: value,
        display: None,
        number_format: None,
    }
}
fn team_event(name: &str, operation: TeamEvent) -> Packet {
    Packet::SetPlayerTeam {
        name: name.into(),
        operation,
    }
}
fn team_add(name: &str, team: &Team) -> Packet {
    team_event(
        name,
        TeamEvent::Add {
            parameters: team.params.clone(),
            players: team.members.iter().cloned().collect(),
        },
    )
}

type ResultText = Result<String, &'static str>;

impl Scoreboard {
    pub(super) fn snapshot(&self) -> Vec<Packet> {
        self.objectives
            .keys()
            .map(|s| objective(s))
            .chain(
                self.displays
                    .iter()
                    .map(|(&slot, name)| Packet::SetDisplayObjective {
                        slot,
                        objective_name: name.clone(),
                    }),
            )
            .chain(
                self.scores
                    .iter()
                    .map(|((owner, name), value)| score(owner, name, *value)),
            )
            .chain(self.teams.iter().map(|(name, t)| team_add(name, t)))
            .collect()
    }
    pub(super) fn allies(&self, a: &str, b: &str) -> bool {
        self.teams
            .values()
            .any(|t| t.params.options & 1 == 0 && t.members.contains(a) && t.members.contains(b))
    }
    pub(super) fn teammates(&self, name: &str) -> Option<&BTreeSet<String>> {
        self.teams
            .values()
            .find(|t| t.members.contains(name))
            .map(|t| &t.members)
    }
    fn set_score(
        &mut self,
        owner: &str,
        name: &str,
        op: &str,
        amount: i32,
    ) -> Result<Packet, &'static str> {
        let key = (owner.into(), name.into());
        if !self.scores.contains_key(&key) && self.scores.len() >= 1024 {
            return Err("Score limit reached");
        }
        let current = self.scores.entry(key).or_default();
        *current = match op {
            "add" => current.wrapping_add(amount),
            "remove" => current.wrapping_sub(amount),
            _ => amount,
        };
        Ok(score(owner, name, *current))
    }
    fn detach(&mut self, players: &[String], packets: &mut Vec<Packet>) {
        for (name, t) in &mut self.teams {
            let removed: Vec<_> = players
                .iter()
                .filter(|p| t.members.remove(*p))
                .cloned()
                .collect();
            if !removed.is_empty() {
                packets.push(team_event(name, TeamEvent::Leave { players: removed }));
            }
        }
    }
}

impl MultiplayerWorld {
    pub(super) fn count_score(&mut self, eid: i32, criterion: &str) {
        let Some(name) = self.players.get(&eid).map(|p| p.name.clone()) else {
            return;
        };
        let objectives: Vec<_> = self
            .board
            .objectives
            .iter()
            .filter(|(_, c)| *c == criterion)
            .map(|(n, _)| n.clone())
            .collect();
        for objective in objectives {
            if let Ok(packet) = self.board.set_score(&name, &objective, "add", 1) {
                self.broadcast_packet(packet);
            }
        }
    }
    fn owner_names(&self, eid: i32, selector: &str) -> Result<Vec<String>, &'static str> {
        if !selector.starts_with('@') {
            return Ok(vec![selector.to_string()]);
        }
        self.target_names(eid, Some(selector))
    }
    fn target_names(&self, eid: i32, selector: Option<&str>) -> Result<Vec<String>, &'static str> {
        let names: Vec<_> = self
            .resolve_player_targets(eid, selector)
            .iter()
            .filter_map(|id| self.players.get(id).map(|p| p.name.clone()))
            .collect();
        if names.is_empty() {
            Err("No matching players")
        } else {
            Ok(names)
        }
    }
    pub(super) fn scoreboard_command(&mut self, eid: i32, args: &[&str]) -> ResultText {
        let mut packets = Vec::new();
        match args {
            ["objectives", "list"] => {
                return Ok(self
                    .board
                    .objectives
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "));
            }
            ["objectives", "add", name, criterion] => {
                if self.board.objectives.contains_key(*name) || self.board.objectives.len() >= 64 {
                    return Err("Duplicate objective or objective limit reached");
                }
                self.board
                    .objectives
                    .insert(name.to_string(), criterion.to_string());
                packets.push(objective(name));
            }
            ["objectives", "remove", name] => {
                self.board
                    .objectives
                    .remove(*name)
                    .ok_or("Unknown objective")?;
                self.board.scores.retain(|(_, obj), _| obj != name);
                self.board.displays.retain(|_, obj| obj != name);
                packets.push(Packet::SetObjective {
                    objective_name: name.to_string(),
                    operation: Objective::Remove,
                });
            }
            ["objectives", "setdisplay", slot, tail @ ..] => {
                let slot = match *slot {
                    "list" => 0,
                    "sidebar" => 1,
                    "below_name" => 2,
                    _ => return Err("Invalid slot"),
                };
                let name = tail.first().copied().unwrap_or_default();
                if name.is_empty() {
                    self.board.displays.remove(&slot);
                } else if self.board.objectives.contains_key(name) {
                    self.board.displays.insert(slot, name.into());
                } else {
                    return Err("Unknown objective");
                }
                packets.push(Packet::SetDisplayObjective {
                    slot,
                    objective_name: name.into(),
                });
            }
            ["players", "list"] => {
                return Ok(self
                    .board
                    .scores
                    .keys()
                    .map(|(o, _)| o.as_str())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()
                    .join(", "));
            }
            ["players", "list", owner] => {
                let names = self.owner_names(eid, owner)?;
                return Ok(self
                    .board
                    .scores
                    .iter()
                    .filter(|((o, _), _)| names.contains(o))
                    .map(|((o, n), s)| format!("{o} {n} = {s}"))
                    .collect::<Vec<_>>()
                    .join(", "));
            }
            ["players", op, owner, tail @ ..] => {
                let owners = self.owner_names(eid, owner)?;
                let name = tail.first().copied();
                if name.is_some_and(|n| !self.board.objectives.contains_key(n)) {
                    return Err("Unknown objective");
                }
                if *op == "reset" {
                    for owner in owners {
                        self.board
                            .scores
                            .retain(|(o, n), _| o != &owner || name.is_some_and(|s| s != n));
                        packets.push(Packet::ResetScore {
                            owner,
                            objective_name: name.map(String::from),
                        });
                    }
                } else {
                    let name = name.ok_or("Expected objective")?;
                    if *op == "get" {
                        let [owner] = owners.as_slice() else {
                            return Err("Expected one score holder");
                        };
                        let value = self
                            .board
                            .scores
                            .get(&(owner.clone(), name.into()))
                            .ok_or("No score")?;
                        return Ok(format!("{owner} {name} = {value}"));
                    }
                    if self.board.objectives.get(name).is_none_or(|s| s != "dummy") {
                        return Err("Read-only objective");
                    }
                    let amount = tail
                        .get(1)
                        .and_then(|s| s.parse().ok())
                        .ok_or("Invalid score")?;
                    let added = owners
                        .iter()
                        .filter(|o| !self.board.scores.contains_key(&((*o).clone(), name.into())))
                        .count();
                    if self.board.scores.len() + added > 1024 {
                        return Err("Score limit reached");
                    }
                    for owner in owners {
                        packets.push(self.board.set_score(&owner, name, op, amount)?);
                    }
                }
            }
            _ => return Err("Invalid scoreboard command"),
        }
        for packet in packets {
            self.broadcast_packet(packet);
        }
        Ok("Scoreboard updated".into())
    }

    pub(super) fn team_command(&mut self, eid: i32, args: &[&str]) -> ResultText {
        let mut packets = Vec::new();
        match args {
            ["list"] => {
                return Ok(self
                    .board
                    .teams
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "));
            }
            ["list", name] => {
                return Ok(self
                    .board
                    .teams
                    .get(*name)
                    .ok_or("Unknown team")?
                    .members
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "));
            }
            ["add", name, tail @ ..] => {
                if self.board.teams.len() >= 64 || self.board.teams.contains_key(*name) {
                    return Err("Duplicate team or team limit reached");
                }
                let t = Team {
                    members: BTreeSet::new(),
                    params: TeamParametersWire {
                        display_name: literal(tail.first().unwrap_or(name).trim_matches('"')),
                        player_prefix: literal(""),
                        player_suffix: literal(""),
                        name_tag_visibility: TeamVisibilityWire::Always,
                        collision_rule: TeamCollisionRuleWire::Always,
                        color: None,
                        options: 3,
                    },
                };
                packets.push(team_add(name, &t));
                self.board.teams.insert(name.to_string(), t);
            }
            ["remove", name] => {
                self.board.teams.remove(*name).ok_or("Unknown team")?;
                packets.push(team_event(name, TeamEvent::Remove));
            }
            ["empty", name] => {
                let t = self.board.teams.get_mut(*name).ok_or("Unknown team")?;
                let players = std::mem::take(&mut t.members).into_iter().collect();
                packets.push(team_event(name, TeamEvent::Leave { players }));
            }
            ["join", name, tail @ ..] => {
                let mut players = self.target_names(eid, tail.first().copied())?;
                let t = self.board.teams.get(*name).ok_or("Unknown team")?;
                players.retain(|p| !t.members.contains(p));
                if t.members.len() + players.len() > 256 {
                    return Err("Team full");
                }
                self.board.detach(&players, &mut packets);
                let t = self.board.teams.get_mut(*name).ok_or("Unknown team")?;
                t.members.extend(players.iter().cloned());
                packets.push(team_event(name, TeamEvent::Join { players }));
            }
            ["leave", selector] => {
                let players = self.target_names(eid, Some(selector))?;
                self.board.detach(&players, &mut packets);
            }
            ["modify", name, key, value] => {
                let p = &mut self
                    .board
                    .teams
                    .get_mut(*name)
                    .ok_or("Unknown team")?
                    .params;
                match *key {
                    "friendlyFire" | "seeFriendlyInvisibles" => {
                        let mask = if *key == "friendlyFire" { 1 } else { 2 };
                        if *value == "true" {
                            p.options |= mask
                        } else {
                            p.options &= !mask
                        }
                    }
                    "color" => {
                        p.color = if *value == "reset" {
                            None
                        } else {
                            Some(
                                COLORS
                                    .iter()
                                    .position(|c| c == value)
                                    .ok_or("Invalid color")? as u8,
                            )
                        }
                    }
                    "prefix" => p.player_prefix = literal(value.trim_matches('"')),
                    "suffix" => p.player_suffix = literal(value.trim_matches('"')),
                    "displayName" => p.display_name = literal(value.trim_matches('"')),
                    _ => return Err("Invalid team property"),
                }
                packets.push(team_event(
                    name,
                    TeamEvent::Change {
                        parameters: p.clone(),
                    },
                ));
            }
            _ => return Err("Invalid team command"),
        }
        for packet in packets {
            self.broadcast_packet(packet);
        }
        Ok("Team updated".into())
    }
}
