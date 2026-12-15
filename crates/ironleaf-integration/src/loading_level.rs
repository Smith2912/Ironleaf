//! Original finite candidate level setup, without transport or authority.
use ironleaf_java::{
    core_profile::{CandidateCoreProfile, CoreProfileError},
    level_setup::{
        Border, ClockList, LevelError, LevelLimits, LevelPayload, LevelSetup, WorldClock,
        encode_level,
    },
};

#[derive(Debug)]
pub enum CandidateLevelError {
    Context,
    Profile(CoreProfileError),
    Level(LevelError),
}

pub struct CandidateLevel {
    pub difficulty: LevelPayload,
    pub border: LevelPayload,
    pub clocks: LevelPayload,
    pub default_spawn: LevelPayload,
    pub tick_rate: LevelPayload,
    pub tick_steps: LevelPayload,
}

pub fn encode_candidate_level(
    profile: &CandidateCoreProfile,
    center_x: i32,
    center_z: i32,
    packed_spawn: i64,
    limits: LevelLimits,
) -> Result<CandidateLevel, CandidateLevelError> {
    encode_candidate_level_with_region(profile, center_x, center_z, packed_spawn, limits, false)
}

pub fn encode_candidate_level_with_region(
    profile: &CandidateCoreProfile,
    center_x: i32,
    center_z: i32,
    packed_spawn: i64,
    limits: LevelLimits,
    region: bool,
) -> Result<CandidateLevel, CandidateLevelError> {
    encode_candidate_level_with_mode(
        profile,
        center_x,
        center_z,
        packed_spawn,
        limits,
        region,
        false,
    )
}

pub fn encode_candidate_level_with_mode(
    profile: &CandidateCoreProfile,
    center_x: i32,
    center_z: i32,
    packed_spawn: i64,
    limits: LevelLimits,
    region: bool,
    streaming: bool,
) -> Result<CandidateLevel, CandidateLevelError> {
    encode_candidate_level_in_dimension(
        profile,
        (center_x, center_z),
        "minecraft:overworld",
        packed_spawn,
        limits,
        region,
        streaming,
    )
}

/// The player's chunk center and world spawn can be in different dimensions.
pub fn encode_candidate_level_in_dimension(
    profile: &CandidateCoreProfile,
    (center_x, center_z): (i32, i32),
    spawn_dimension: &str,
    packed_spawn: i64,
    limits: LevelLimits,
    region: bool,
    streaming: bool,
) -> Result<CandidateLevel, CandidateLevelError> {
    let registry = profile
        .registries()
        .iter()
        .find(|registry| registry.registry == "minecraft:world_clock")
        .ok_or(CandidateLevelError::Context)?;
    if registry.entries.len() > 4 {
        return Err(CandidateLevelError::Context);
    }
    let mut clocks = [WorldClock {
        id: 0,
        total_ticks: 0,
        partial_ticks: 0.0,
        rate: 0.0,
    }; 4];
    for (clock, entry) in clocks.iter_mut().zip(registry.entries) {
        clock.id = profile
            .id("minecraft:world_clock", entry)
            .map_err(CandidateLevelError::Profile)?
            .wire_id();
    }
    let difficulty = encode_level(
        &LevelSetup::Difficulty {
            difficulty: 2,
            locked: false,
        },
        limits,
    )
    .map_err(CandidateLevelError::Level)?;
    let border_spec = if streaming {
        Border {
            center_x: 0.0,
            center_z: 0.0,
            current_size: 59_999_968.0,
            target_size: 59_999_968.0,
            remaining_ticks: 0,
            absolute_maximum: 29_999_984,
            warning_blocks: 0,
            warning_ticks: 0,
        }
    } else {
        Border {
            center_x: f64::from(center_x) * 16.0 + 8.0,
            center_z: f64::from(center_z) * 16.0 + 8.0,
            current_size: if region { 48.0 } else { 16.0 },
            target_size: if region { 48.0 } else { 16.0 },
            remaining_ticks: 0,
            absolute_maximum: 33_554_432,
            warning_blocks: 0,
            warning_ticks: 0,
        }
    };
    let border = encode_level(&LevelSetup::Border(border_spec), limits)
        .map_err(CandidateLevelError::Level)?;
    let clocks = encode_level(
        &LevelSetup::Clocks {
            game_time: 0,
            clocks: ClockList::new(&clocks[..registry.entries.len()])
                .map_err(CandidateLevelError::Level)?,
        },
        limits,
    )
    .map_err(CandidateLevelError::Level)?;
    let default_spawn = encode_level(
        &LevelSetup::DefaultSpawn {
            dimension: spawn_dimension,
            packed_position: packed_spawn,
            yaw: if region { -90.0 } else { 0.0 },
            pitch: 0.0,
        },
        limits,
    )
    .map_err(CandidateLevelError::Level)?;
    let tick_rate = encode_level(
        &LevelSetup::TickRate {
            rate: 20.0,
            frozen: false,
        },
        limits,
    )
    .map_err(CandidateLevelError::Level)?;
    let tick_steps =
        encode_level(&LevelSetup::TickSteps(0), limits).map_err(CandidateLevelError::Level)?;
    Ok(CandidateLevel {
        difficulty,
        border,
        clocks,
        default_spawn,
        tick_rate,
        tick_steps,
    })
}

#[cfg(test)]
mod tests {
    use super::{encode_candidate_level_with_mode, encode_candidate_level_with_region};
    use ironleaf_java::{
        core_profile::CandidateCoreProfile,
        level_setup::{Border, LevelLimits, LevelSetup, decode_level},
    };

    #[test]
    fn default_spawn_yaw_faces_east_in_region_and_south_in_yard() -> Result<(), String> {
        let profile = CandidateCoreProfile::new().map_err(|error| format!("{error:?}"))?;
        let limits = LevelLimits {
            maximum_payload_bytes: 256,
        };

        let yard = encode_candidate_level_with_region(&profile, 0, 0, 0, limits, false)
            .map_err(|error| format!("{error:?}"))?;
        let region = encode_candidate_level_with_region(&profile, 0, 0, 0, limits, true)
            .map_err(|error| format!("{error:?}"))?;

        let yard_spawn = decode_level(0x63, yard.default_spawn.as_bytes(), limits)
            .map_err(|error| format!("{error:?}"))?;
        let region_spawn = decode_level(0x63, region.default_spawn.as_bytes(), limits)
            .map_err(|error| format!("{error:?}"))?;

        assert_eq!(
            yard_spawn,
            LevelSetup::DefaultSpawn {
                dimension: "minecraft:overworld",
                packed_position: 0,
                yaw: 0.0,
                pitch: 0.0,
            }
        );
        assert_eq!(
            region_spawn,
            LevelSetup::DefaultSpawn {
                dimension: "minecraft:overworld",
                packed_position: 0,
                yaw: -90.0,
                pitch: 0.0,
            }
        );

        let streaming = encode_candidate_level_with_mode(&profile, 3, -4, 0, limits, true, true)
            .map_err(|error| format!("{error:?}"))?;
        let streaming_border = decode_level(0x2c, streaming.border.as_bytes(), limits)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(
            streaming_border,
            LevelSetup::Border(Border {
                center_x: 0.0,
                center_z: 0.0,
                current_size: 59_999_968.0,
                target_size: 59_999_968.0,
                remaining_ticks: 0,
                absolute_maximum: 29_999_984,
                warning_blocks: 0,
                warning_ticks: 0,
            })
        );
        Ok(())
    }
}
