//! One rule schema for simulation, commands and ILRG validation.
use crate::world_ticks::MAX_RANDOM_TICK_SPEED;
use std::collections::BTreeMap;
/// Single typed MC 26.3 game rule entry in [`GameRuleMap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameRuleValue {
    Bool(bool),
    Int { value: i32, min: i32, max: i32 },
}

impl GameRuleValue {
    fn format_value(self) -> String {
        match self {
            Self::Bool(b) => b.to_string(),
            Self::Int { value, .. } => value.to_string(),
        }
    }
}

/// Complete 59 MC 26.3 `GameRules` (`net.minecraft.world.level.gamerules.GameRules`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRuleMap {
    rules: BTreeMap<&'static str, GameRuleValue>,
}

impl Default for GameRuleMap {
    fn default() -> Self {
        Self::new()
    }
}

impl GameRuleMap {
    /// Constructs the 59 vanilla MC 26.3 gamerules with exact default values and bounds.
    pub fn new() -> Self {
        let mut rules = BTreeMap::new();
        let bools: &[(&'static str, bool)] = &[
            ("advance_time", true),
            ("advance_weather", true),
            ("allow_entering_nether_using_portals", true),
            ("block_drops", true),
            ("block_explosion_drop_decay", true),
            ("command_blocks_work", true),
            ("command_block_output", true),
            ("drowning_damage", true),
            ("elytra_movement_check", true),
            ("ender_pearls_vanish_on_death", true),
            ("entity_drops", true),
            ("fall_damage", true),
            ("fire_damage", true),
            ("forgive_dead_players", true),
            ("freeze_damage", true),
            ("global_sound_events", true),
            ("immediate_respawn", false),
            ("keep_inventory", false),
            ("lava_source_conversion", false),
            ("limited_crafting", false),
            ("locator_bar", true),
            ("log_admin_commands", true),
            ("mob_drops", true),
            ("mob_explosion_drop_decay", true),
            ("mob_griefing", true),
            ("natural_health_regeneration", true),
            ("player_movement_check", true),
            ("projectiles_can_break_blocks", true),
            ("pvp", true),
            ("raids", true),
            ("reduced_debug_info", false),
            ("send_command_feedback", true),
            ("show_advancement_messages", true),
            ("show_death_messages", true),
            ("spawner_blocks_work", true),
            ("spawn_mobs", true),
            ("spawn_monsters", true),
            ("spawn_patrols", true),
            ("spawn_phantoms", true),
            ("spawn_wandering_traders", true),
            ("spawn_wardens", true),
            ("spectators_generate_chunks", true),
            ("spread_vines", true),
            ("tnt_explodes", true),
            ("tnt_explosion_drop_decay", false),
            ("universal_anger", false),
            ("water_source_conversion", true),
        ];
        for &(k, v) in bools {
            rules.insert(k, GameRuleValue::Bool(v));
        }
        let ints: &[(&'static str, i32, i32, i32)] = &[
            ("fire_spread_radius_around_player", 128, -1, i32::MAX),
            ("max_block_modifications", 32_768, 1, i32::MAX),
            ("max_command_forks", 65_536, 0, i32::MAX),
            ("max_command_sequence_length", 65_536, 0, i32::MAX),
            ("max_entity_cramming", 24, 0, i32::MAX),
            ("max_minecart_speed", 8, 1, 1000),
            ("max_snow_accumulation_height", 1, 0, 8),
            ("players_nether_portal_creative_delay", 0, 0, i32::MAX),
            ("players_nether_portal_default_delay", 80, 0, i32::MAX),
            ("players_sleeping_percentage", 100, 0, i32::MAX),
            ("random_tick_speed", 3, 0, MAX_RANDOM_TICK_SPEED as i32),
            ("respawn_radius", 10, 0, i32::MAX),
        ];
        for &(k, value, min, max) in ints {
            rules.insert(k, GameRuleValue::Int { value, min, max });
        }
        Self { rules }
    }

    pub fn canonical_key(name: &str) -> &str {
        let bare = name.strip_prefix("minecraft:").unwrap_or(name);
        match bare {
            "do_daylight_cycle" | "doDaylightCycle" => "advance_time",
            "do_weather_cycle" | "doWeatherCycle" => "advance_weather",
            "natural_regeneration" | "naturalRegeneration" => "natural_health_regeneration",
            "keepInventory" => "keep_inventory",
            "do_immediate_respawn" | "doImmediateRespawn" => "immediate_respawn",
            "drowningDamage" => "drowning_damage",
            "fallDamage" => "fall_damage",
            "fireDamage" => "fire_damage",
            "freezeDamage" => "freeze_damage",
            "playersSleepingPercentage" => "players_sleeping_percentage",
            "randomTickSpeed" => "random_tick_speed",
            "maxEntityCramming" => "max_entity_cramming",
            "mobGriefing" => "mob_griefing",
            "commandModificationBlockLimit" => "max_block_modifications",
            "disablePlayerMovementCheck" => "player_movement_check",
            "disableElytraMovementCheck" => "elytra_movement_check",
            _ => bare,
        }
    }

    /// Registered settings are retained for client compatibility. Commands
    /// disclose which settings currently have no consumer in this runtime.
    pub fn has_runtime_effect(name: &str) -> bool {
        matches!(
            Self::canonical_key(name),
            "advance_time"
                | "advance_weather"
                | "allow_entering_nether_using_portals"
                | "block_drops"
                | "command_blocks_work"
                | "drowning_damage"
                | "elytra_movement_check"
                | "fall_damage"
                | "fire_damage"
                | "fire_spread_radius_around_player"
                | "freeze_damage"
                | "immediate_respawn"
                | "keep_inventory"
                | "max_block_modifications"
                | "max_entity_cramming"
                | "max_minecart_speed"
                | "mob_drops"
                | "natural_health_regeneration"
                | "player_movement_check"
                | "players_nether_portal_creative_delay"
                | "players_nether_portal_default_delay"
                | "players_sleeping_percentage"
                | "pvp"
                | "raids"
                | "random_tick_speed"
                | "spawn_mobs"
                | "spawn_monsters"
                | "spawn_patrols"
                | "spawn_wardens"
                | "spawner_blocks_work"
        )
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<String> {
        let key = Self::canonical_key(name);
        self.rules.get(key).map(|v| v.format_value())
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<String, String> {
        let key = Self::canonical_key(name);
        let Some(entry) = self.rules.get_mut(key) else {
            return Err(format!("unknown gamerule `{name}`"));
        };
        let trimmed = value.trim();
        match entry {
            GameRuleValue::Bool(cur) => {
                let parsed = match trimmed {
                    "true" | "TRUE" | "1" => true,
                    "false" | "FALSE" | "0" => false,
                    _ => return Err(format!("invalid boolean `{value}` for gamerule `{key}`")),
                };
                *cur = parsed;
                Ok(parsed.to_string())
            }
            GameRuleValue::Int {
                value: cur,
                min,
                max,
            } => {
                let parsed = trimmed
                    .parse::<i32>()
                    .map_err(|_| format!("invalid integer `{value}` for gamerule `{key}`"))?;
                if parsed < *min || parsed > *max {
                    return Err(format!(
                        "gamerule `{key}` value {parsed} out of range [{min}, {max}]"
                    ));
                }
                *cur = parsed;
                Ok(parsed.to_string())
            }
        }
    }

    pub fn rule_bool(&self, name: &str) -> bool {
        let key = Self::canonical_key(name);
        matches!(self.rules.get(key), Some(GameRuleValue::Bool(true)))
    }

    pub fn rule_i32(&self, name: &str) -> i32 {
        let key = Self::canonical_key(name);
        match self.rules.get(key) {
            Some(GameRuleValue::Int { value, .. }) => *value,
            Some(GameRuleValue::Bool(b)) => i32::from(*b),
            None => 0,
        }
    }

    /// Returns all 59 `(minecraft:<key>, value)` pairs formatted for `ClientboundGameRuleValuesPacket`.
    pub fn all_pairs(&self) -> Vec<(String, String)> {
        self.rules
            .iter()
            .map(|(k, v)| (format!("minecraft:{k}"), v.format_value()))
            .collect()
    }
}
