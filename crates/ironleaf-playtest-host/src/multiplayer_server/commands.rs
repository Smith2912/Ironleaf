use super::*;
use ironleaf_host::commands::MultiplayerCommand;
use multiplayer_packets::{ClientboundMultiplayer as Packet, ParticleRandomization};

fn source(value: &str) -> Result<SoundSource, &'static str> {
    Ok(match value {
        "master" => SoundSource::Master,
        "music" => SoundSource::Music,
        "record" => SoundSource::Records,
        "weather" => SoundSource::Weather,
        "block" => SoundSource::Blocks,
        "hostile" => SoundSource::Hostile,
        "neutral" => SoundSource::Neutral,
        "player" => SoundSource::Players,
        "ambient" => SoundSource::Ambient,
        "voice" => SoundSource::Voice,
        _ => return Err("Unknown sound source"),
    })
}
fn coordinate(token: &str, base: f64) -> Result<f64, &'static str> {
    let value = if token == "~" {
        base
    } else if let Some(delta) = token.strip_prefix('~') {
        base + delta.parse::<f64>().map_err(|_| "Invalid offset")?
    } else {
        token.parse().map_err(|_| "Invalid coordinate")?
    };
    if value.abs() <= 30_000_000. {
        Ok(value)
    } else {
        Err("Coordinate out of range")
    }
}

impl MultiplayerWorld {
    pub(super) fn send_packet(&mut self, eid: i32, packet: Packet) {
        if let Some(p) = self.players.get_mut(&eid)
            && let Ok(frame) = encode_multiplayer_frame(&packet)
        {
            p.push_frame(frame);
        }
    }
    pub(super) fn broadcast_packet(&mut self, packet: Packet) {
        if let Ok(frame) = encode_multiplayer_frame(&packet) {
            self.push_frame_to_all(frame);
        }
    }
    fn targets(&self, eid: i32, selector: &str) -> Result<Vec<i32>, &'static str> {
        let ids = self.resolve_player_targets(eid, Some(selector));
        if ids.is_empty() {
            Err("No matching players")
        } else {
            Ok(ids)
        }
    }
    fn one_target(&self, eid: i32, selector: &str) -> Result<i32, &'static str> {
        match self.targets(eid, selector)?.as_slice() {
            [id] => Ok(*id),
            _ => Err("Expected one player"),
        }
    }
    pub(super) fn multiplayer_command(
        &mut self,
        eid: i32,
        cmd: MultiplayerCommand,
    ) -> Result<String, &'static str> {
        let caller = self.players.get(&eid).ok_or("Unknown sender")?;
        if caller.op_level < cmd.level {
            return Err("You do not have permission to use this command");
        }
        let (name, dim, pos, level) = (
            caller.name.clone(),
            caller.dimension,
            caller.position,
            caller.op_level,
        );
        let args: Vec<_> = cmd.args.iter().map(String::as_str).collect();
        let args = args.as_slice();
        let text = |raw: &str| NbtTextComponent::literal(raw.trim_matches('"'));
        let number = |raw: &str| raw.parse::<i32>().map_err(|_| "Invalid number");
        let (selector, packet) = match (cmd.name.as_str(), args) {
            ("team", _) => return self.team_command(eid, args),
            ("scoreboard", _) => return self.scoreboard_command(eid, args),
            ("advancement", _) => return self.advancement_command(eid, args),
            ("save-all", _) => {
                self.coordinator
                    .enqueue_checkpoint()
                    .map_err(|_| "Checkpoint failed")?;
                if args == ["flush"] {
                    self.coordinator
                        .flush_persistence()
                        .map_err(|_| "Flush failed")?;
                }
                return Ok("Checkpoint requested".into());
            }
            ("me", [message]) => {
                self.broadcast_packet(Packet::SystemChat {
                    content: NbtTextComponent::literal(format!("* {name} {message}")),
                    overlay: false,
                });
                return Ok(String::new());
            }
            ("teammsg" | "tm", [message]) => {
                let members = self.board.teammates(&name).ok_or("You are not on a team")?;
                let frame = encode_system_chat_frame(format!("[Team] <{name}> {message}"))?;
                for p in self
                    .players
                    .values_mut()
                    .filter(|p| members.contains(&p.name))
                {
                    p.push_frame(frame.clone());
                }
                return Ok(String::new());
            }
            ("tag", [selector, op, tail @ ..]) => {
                let mut list = Vec::new();
                for id in self.targets(eid, selector)? {
                    let p = self.players.get_mut(&id).ok_or("Missing player")?;
                    match (*op, tail) {
                        ("list", []) => list.push(format!(
                            "{}: {}",
                            p.name,
                            p.progress
                                .tags
                                .iter()
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                        ("add", [tag]) if p.progress.tags.len() < 128 => {
                            p.progress.tags.insert(tag.to_string());
                        }
                        ("remove", [tag]) => {
                            p.progress.tags.remove(*tag);
                        }
                        _ => return Err("Tag limit reached"),
                    }
                }
                return Ok(if list.is_empty() {
                    "Tags updated".into()
                } else {
                    list.join("\n")
                });
            }
            ("kick" | "op" | "deop", [selector, tail @ ..]) => {
                let targets = self.targets(eid, selector)?;
                if targets
                    .iter()
                    .any(|id| self.players.get(id).is_some_and(|p| p.op_level > level))
                {
                    return Err("Target has higher permissions");
                }
                for id in targets {
                    match cmd.name.as_str() {
                        "kick" => self.disconnect_player(
                            id,
                            tail.first().copied().unwrap_or("Kicked by an operator"),
                        ),
                        "op" => self.set_player_op_level(id, level),
                        _ => self.set_player_op_level(id, 0),
                    }
                }
                return Ok("Updated online players".into());
            }
            ("rotate", [selector, yaw, pitch]) => {
                for target in self.targets(eid, selector)? {
                    let p = self.players.get(&target).ok_or("Missing player")?;
                    let [x, y, z] = p.position;
                    let yaw = coordinate(yaw, p.yaw as f64)? as f32;
                    let pitch = coordinate(pitch, p.pitch as f64)?.clamp(-90., 90.) as f32;
                    self.teleport_player_to(target, p.dimension, x, y, z, yaw, pitch);
                }
                return Ok("Rotation updated".into());
            }
            ("damage", [selector, value]) => {
                let target = self.one_target(eid, selector)?;
                let p = self.players.get(&target).ok_or("Missing player")?;
                if p.invulnerable || p.dead {
                    return Err("Target cannot take damage");
                }
                let uuid = p.uuid;
                let amount = value.parse().map_err(|_| "Invalid amount")?;
                let lost = self
                    .coordinator
                    .runtime_mut()
                    .apply_player_damage(uuid, amount, SimDamageKind::Generic, None)
                    .map_err(|_| "Damage failed")?;
                self.coordinator
                    .sync_runtime_player_vitals_to_coordinator(uuid);
                if self
                    .coordinator
                    .runtime()
                    .players
                    .get(&uuid)
                    .is_some_and(|rp| rp.health <= 0.)
                {
                    self.kill_session_player(target);
                } else {
                    self.flush_runtime_events_for_player(uuid);
                }
                return Ok(format!("Dealt {lost} damage"));
            }
            ("spectate", [selector, tail @ ..]) => {
                let target = self.one_target(eid, selector)?;
                let viewer = self.one_target(eid, tail.first().copied().unwrap_or("@s"))?;
                if self.players.get(&viewer).is_none_or(|p| {
                    p.game_mode != GameModeWire::Spectator
                        || self
                            .players
                            .get(&target)
                            .is_none_or(|t| t.dimension != p.dimension)
                }) {
                    return Err("Expected a spectator in the same dimension");
                }
                self.handle_spectator_action(viewer, Some(target));
                self.send_packet(viewer, Packet::SetCamera { camera_id: target });
                return Ok(String::new());
            }
            ("particle", [kind, tail @ ..]) => {
                let particle = match kind.trim_start_matches("minecraft:") {
                    "angry_villager" => ParticleData::Simple(0),
                    "dust" => ParticleData::Dust {
                        color: 0xff0000,
                        scale: 1.,
                    },
                    _ => return Err("Supported particles are angry_villager and dust"),
                };
                let mut position = pos;
                for (v, t) in position.iter_mut().zip(tail) {
                    *v = coordinate(t, *v)?;
                }
                let frame = encode_multiplayer_frame(&Packet::LevelParticles {
                    particle,
                    position,
                    override_limiter: false,
                    always_show: false,
                    offset: [0.; 3],
                    max_speed: [0.; 3],
                    count: 1,
                    randomization: ParticleRandomization::Default,
                })?;
                self.push_frame_to_dim(dim, frame);
                return Ok(String::new());
            }
            ("playsound", [sound, channel, targets]) => {
                let [x_scaled_8, y_scaled_8, z_scaled_8] = pos.map(|x| (x * 8.) as i32);
                (
                    targets,
                    Packet::Sound {
                        sound: SoundHolder::Direct {
                            location: sound.to_string(),
                            fixed_range: None,
                        },
                        source: source(channel)?,
                        x_scaled_8,
                        y_scaled_8,
                        z_scaled_8,
                        volume: 1.,
                        pitch: 1.,
                        seed: self.world_tick as i64,
                    },
                )
            }
            ("stopsound", [targets, tail @ ..]) => (
                targets,
                Packet::StopSound {
                    source: tail
                        .first()
                        .filter(|s| **s != "*")
                        .map(|s| source(s))
                        .transpose()?,
                    name: tail.get(1).map(|s| s.to_string()),
                },
            ),
            ("tellraw", [targets, body]) => (
                targets,
                Packet::SystemChat {
                    content: text(body),
                    overlay: false,
                },
            ),
            ("title", [targets, kind @ ("clear" | "reset")]) => (
                targets,
                Packet::ClearTitles {
                    reset_times: *kind == "reset",
                },
            ),
            ("title", [targets, "title", body]) => {
                (targets, Packet::SetTitleText { text: text(body) })
            }
            ("title", [targets, "subtitle", body]) => {
                (targets, Packet::SetSubtitleText { text: text(body) })
            }
            ("title", [targets, "actionbar", body]) => {
                (targets, Packet::SetActionBarText { text: text(body) })
            }
            ("title", [targets, "times", a, b, c]) => (
                targets,
                Packet::SetTitlesAnimation {
                    fade_in: number(a)?,
                    stay: number(b)?,
                    fade_out: number(c)?,
                },
            ),
            _ => return Err("Invalid command syntax"),
        };
        let targets = self.targets(eid, selector)?;
        let frame = encode_multiplayer_frame(&packet)?;
        for id in targets {
            if let Some(p) = self.players.get_mut(&id) {
                p.push_frame(frame.clone());
            }
        }
        Ok(String::new())
    }
}
