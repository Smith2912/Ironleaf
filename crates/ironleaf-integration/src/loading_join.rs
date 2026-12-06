//! Pure original legacy one-chunk Join encoding. No qualification or loading authority.
use ironleaf_java::{
    core_profile::ScopedId,
    join::{CommonSpawnInfo, JoinError, JoinFields, JoinInput, JoinLimits, encode_join},
};

/// Encodes the existing fixed legacy setup values. The caller owns all model and
/// session checks; the profile ordinal is not verified reference wire evidence.
/// Its maximum_players = 1 is legacy-only, not a shared two-player setup.
pub fn encode_candidate_join(
    player_id: i32,
    seed: i64,
    sea_level: i32,
    dimension: ScopedId,
) -> Result<Vec<u8>, JoinError> {
    encode_candidate_join_with_region(player_id, seed, sea_level, dimension, false)
}

pub fn encode_candidate_join_with_region(
    player_id: i32,
    seed: i64,
    sea_level: i32,
    dimension: ScopedId,
    region: bool,
) -> Result<Vec<u8>, JoinError> {
    encode_candidate_join_with_radius(
        player_id,
        seed,
        sea_level,
        dimension,
        region,
        if region { 2 } else { 1 },
        1,
    )
}

pub fn encode_candidate_join_with_radius(
    player_id: i32,
    seed: i64,
    sea_level: i32,
    dimension: ScopedId,
    region: bool,
    chunk_radius: i32,
    simulation_distance: i32,
) -> Result<Vec<u8>, JoinError> {
    encode_join(
        JoinInput {
            dimensions: &["minecraft:overworld"],
            fields: JoinFields {
                player_id,
                hardcore: false,
                maximum_players: 1,
                chunk_radius,
                simulation_distance,
                reduced_debug_info: false,
                show_death_screen: true,
                limited_crafting: false,
                spawn: CommonSpawnInfo {
                    dimension_type: dimension.wire_id(),
                    dimension_key: "minecraft:overworld",
                    seed,
                    current_mode: 0,
                    previous_mode: None,
                    debug: false,
                    flat: !region,
                    last_death: None,
                    portal_cooldown: 0,
                    sea_level,
                },
                online_mode: true,
                secure_chat: false,
            },
        },
        JoinLimits {
            maximum_payload_bytes: 1024,
            maximum_dimensions: 4,
            maximum_identifier_bytes: 128,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{encode_candidate_join_with_radius, encode_candidate_join_with_region};
    use ironleaf_java::{
        core_profile::CandidateCoreProfile,
        join::{JoinLimits, decode_join},
    };

    #[test]
    fn region_flag_clears_flat_world_for_normal_sky_and_keeps_yard_flat() -> Result<(), String> {
        let profile = CandidateCoreProfile::new().map_err(|error| format!("{error:?}"))?;
        let dimension = profile
            .id("minecraft:dimension_type", "minecraft:overworld")
            .map_err(|error| format!("{error:?}"))?;
        let limits = JoinLimits {
            maximum_payload_bytes: 1024,
            maximum_dimensions: 4,
            maximum_identifier_bytes: 128,
        };

        let yard_raw = encode_candidate_join_with_region(9, 123, 63, dimension, false)
            .map_err(|error| format!("{error:?}"))?;
        let region_raw = encode_candidate_join_with_region(9, 123, 63, dimension, true)
            .map_err(|error| format!("{error:?}"))?;

        let yard = decode_join(&yard_raw, limits).map_err(|error| format!("{error:?}"))?;
        let region = decode_join(&region_raw, limits).map_err(|error| format!("{error:?}"))?;

        assert!(yard.fields().spawn.flat);
        assert_eq!(yard.fields().chunk_radius, 1);
        assert!(!region.fields().spawn.flat);
        assert_eq!(region.fields().chunk_radius, 2);

        let streaming_raw = encode_candidate_join_with_radius(9, 123, 63, dimension, true, 3, 3)
            .map_err(|error| format!("{error:?}"))?;
        let streaming =
            decode_join(&streaming_raw, limits).map_err(|error| format!("{error:?}"))?;
        assert!(!streaming.fields().spawn.flat);
        assert_eq!(streaming.fields().chunk_radius, 3);
        assert_eq!(streaming.fields().simulation_distance, 3);
        Ok(())
    }
}
