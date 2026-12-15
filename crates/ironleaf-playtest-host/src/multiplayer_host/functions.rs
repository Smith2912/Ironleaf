//! Bounded server-side function execution. No impersonation of a connected player.
use super::{BlockPos, DimensionId, MultiplayerWorldCoordinator};
use ironleaf_host::commands::{
    ParsedCommand, SetBlockMode, TimeSubcommand, WeatherMode, parse_command,
};
use std::{collections::BTreeMap, io::Read, path::Path};

const MAX_FUNCTIONS: usize = 256;
const MAX_COMMANDS: usize = 64;
const MAX_BYTES: usize = 16 * 1024;
const MAX_DUE: usize = 16;

#[derive(Default)]
pub(super) struct Functions {
    entries: BTreeMap<String, Vec<ParsedCommand>>,
    tags: BTreeMap<String, Vec<String>>,
}

fn valid_part(part: &str) -> bool {
    !matches!(part, "" | "." | "..")
        && part
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-.".contains(&b))
}

fn valid_id(name: &str) -> bool {
    name.len() < 256
        && name
            .split_once(':')
            .is_some_and(|(ns, path)| valid_part(ns) && path.split('/').all(valid_part))
}

impl Functions {
    fn register(&mut self, name: &str, source: &str) -> Result<(), &'static str> {
        if !valid_id(name) || source.len() > MAX_BYTES || self.entries.len() >= MAX_FUNCTIONS {
            return Err("Invalid or oversized function");
        }
        let mut commands = Vec::new();
        for line in source
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            if commands.len() >= MAX_COMMANDS {
                return Err("Too many commands");
            }
            let command = parse_command(line).map_err(|_| "Invalid function command")?;
            match command {
                ParsedCommand::Time(
                    TimeSubcommand::Set(_)
                    | TimeSubcommand::Add(_)
                    | TimeSubcommand::Freeze
                    | TimeSubcommand::Resume,
                )
                | ParsedCommand::Weather { .. }
                | ParsedCommand::GameRule { value: Some(_), .. }
                | ParsedCommand::SetBlock {
                    mode: SetBlockMode::Keep | SetBlockMode::Replace,
                    ..
                }
                | ParsedCommand::Schedule { .. } => commands.push(command),
                _ => return Err("Unsupported server function command"),
            }
        }
        self.entries.insert(name.to_owned(), commands);
        Ok(())
    }

    /// Read only regular files from the operator's functions directory at startup.
    pub(super) fn load(save: Option<&Path>) -> Result<Self, String> {
        let mut registry = Self::default();
        let Some(root) = save.map(|p| p.join("functions")) else {
            return Ok(registry);
        };
        if !root.exists() {
            return Ok(registry);
        }
        let mut dirs = vec![(root, String::new())];
        let mut budget = 1024usize;
        while let Some((dir, prefix)) = dirs.pop() {
            if dir.is_symlink() {
                continue;
            }
            for result in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
                budget = budget.checked_sub(1).ok_or("Too many function files")?;
                let entry = result.map_err(|e| e.to_string())?;
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "Invalid function name")?;
                if kind.is_dir() && valid_part(&name) {
                    let sep = if prefix.is_empty() { ":" } else { "/" };
                    let next = format!("{prefix}{name}{sep}");
                    if next.len() >= 256 {
                        return Err("Function path too long".into());
                    }
                    dirs.push((entry.path(), next));
                } else if kind.is_file()
                    && let Some(stem) = name.strip_suffix(".mcfunction")
                {
                    let mut source = String::new();
                    std::fs::File::open(entry.path())
                        .map_err(|e| e.to_string())?
                        .take((MAX_BYTES + 1) as u64)
                        .read_to_string(&mut source)
                        .map_err(|e| e.to_string())?;
                    let id = format!("{prefix}{stem}");
                    registry
                        .register(&id, &source)
                        .map_err(|e| format!("{id}: {e}"))?;
                }
            }
        }
        Ok(registry)
    }

    pub(super) fn resolve(&self, name: &str) -> Option<Vec<ParsedCommand>> {
        if let Some(tag) = name.strip_prefix('#') {
            let mut result = Vec::new();
            for id in self.tags.get(tag)? {
                let commands = self.entries.get(id)?;
                if result.len() + commands.len() > MAX_COMMANDS {
                    return None;
                }
                result.extend_from_slice(commands);
            }
            Some(result)
        } else {
            self.entries.get(name).cloned()
        }
    }
}

impl MultiplayerWorldCoordinator {
    pub fn register_function(&mut self, name: &str, source: &str) -> Result<(), &'static str> {
        self.functions.register(name, source)
    }

    pub fn register_function_tag(
        &mut self,
        name: &str,
        members: &[&str],
    ) -> Result<(), &'static str> {
        if !valid_id(name)
            || members.len() > MAX_COMMANDS
            || self.functions.tags.len() >= MAX_FUNCTIONS
        {
            return Err("Invalid function tag");
        }
        let mut count = 0;
        for &member in members {
            count += self
                .functions
                .entries
                .get(member)
                .ok_or("Unknown function")?
                .len();
            if count > MAX_COMMANDS {
                return Err("Too many commands in tag");
            }
        }
        self.functions.tags.insert(
            name.to_owned(),
            members.iter().map(|s| (*s).to_owned()).collect(),
        );
        Ok(())
    }

    pub fn schedule_function(
        &mut self,
        name: &str,
        delay: Option<u64>,
        replace: bool,
    ) -> Result<String, &'static str> {
        let message = if let Some(delay) = delay {
            if delay == 0 || self.functions.resolve(name).is_none() {
                return Err("Unknown function or invalid delay");
            }
            let due = self
                .runtime
                .world_tick
                .checked_add(delay)
                .ok_or("Deadline out of range")?;
            if !self.runtime.timers.schedule(name, due, replace) {
                return Err("Duplicate deadline or timer capacity reached");
            }
            format!("Scheduled {name} at tick {due}")
        } else {
            let count = self.runtime.timers.remove(name);
            format!("Cleared {count} scheduled calls")
        };
        self.dirty_since_enqueue = true;
        Ok(message)
    }

    pub(super) fn run_due_functions(&mut self) {
        let due = self
            .runtime
            .timers
            .drain_due(self.runtime.world_tick, MAX_DUE);
        for name in due {
            self.dirty_since_enqueue = true;
            let Some(commands) = self.functions.resolve(&name) else {
                continue;
            };
            for command in commands {
                match command {
                    ParsedCommand::Time(sub) => match sub {
                        TimeSubcommand::Set(t) => self.runtime.day_time = t.max(0) as u64,
                        TimeSubcommand::Add(t) => {
                            self.runtime.day_time = self.runtime.day_time.saturating_add_signed(t)
                        }
                        TimeSubcommand::Freeze => {
                            let _ = self.runtime.set_gamerule("advance_time", "false");
                        }
                        TimeSubcommand::Resume => {
                            let _ = self.runtime.set_gamerule("advance_time", "true");
                        }
                        TimeSubcommand::Query(_) => {}
                    },
                    ParsedCommand::GameRule {
                        rule,
                        value: Some(value),
                    } => {
                        let _ = self.runtime.set_gamerule(&rule, &value);
                    }
                    ParsedCommand::Weather {
                        mode,
                        duration_seconds,
                    } => {
                        self.runtime.set_weather_state(
                            !matches!(mode, WeatherMode::Clear),
                            matches!(mode, WeatherMode::Thunder),
                            duration_seconds.unwrap_or(300).clamp(1, 1_000_000) as u32 * 20,
                        );
                    }
                    ParsedCommand::SetBlock {
                        x,
                        y,
                        z,
                        mode,
                        block,
                    } => {
                        let spawn = self.runtime.default_spawn_pos;
                        let pos = BlockPos {
                            x: x.resolve(f64::from(spawn.x)).floor() as i32,
                            y: y.resolve(f64::from(spawn.y)).floor() as i32,
                            z: z.resolve(f64::from(spawn.z)).floor() as i32,
                        };
                        let dim = DimensionId::Overworld;
                        if pos.x.unsigned_abs() <= 29_999_984
                            && pos.z.unsigned_abs() <= 29_999_984
                            && (-64..320).contains(&pos.y)
                            && (mode != SetBlockMode::Keep
                                || self
                                    .runtime
                                    .get_block(dim, pos)
                                    .is_ok_and(ironleaf_model::blocks::is_air))
                        {
                            let _ = self.runtime.set_block_by_name(dim, pos, &block);
                        }
                    }
                    ParsedCommand::Schedule {
                        name,
                        delay,
                        replace,
                    } => {
                        let _ = self.schedule_function(&name, delay, replace);
                    }
                    _ => {}
                }
            }
            self.sync_day_time_from_runtime();
        }
    }
}
