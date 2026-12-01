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
    encode_join(
        JoinInput {
            dimensions: &["minecraft:overworld"],
            fields: JoinFields {
                player_id,
                hardcore: false,
                maximum_players: 1,
                chunk_radius: if region { 2 } else { 1 },
                simulation_distance: 1,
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
                    flat: true,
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
