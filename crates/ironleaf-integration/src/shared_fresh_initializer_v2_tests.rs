use super::*;
use ironleaf_model::BlockState;
use ironleaf_storage::shared_alpha_v2::{AlphaBiomeV2, AlphaDimensionV2, OriginalGenerationV2};

fn input() -> FreshV2Input {
    FreshV2Input {
        policy: AlphaWorldPolicyV2 {
            world_id: [5; 16], policy_id: [6; 16], protocol_version: 777,
            dimension: AlphaDimensionV2::Overworld, biome: AlphaBiomeV2::Plains,
            dimension_id: 0, biome_id: 0, minimum_y: -64, height: 384,
            sea_level: 63, join_seed: 7, generation_kind: OriginalGenerationV2::FixedYardV1,
            generation_seed: None, generation_settings: [8; 32],
            motion_profile_bits: [0.42f64, 0.08, 0.98, 1.2].map(f64::to_bits), scheduler_version: 1,
        },
        identities: [[1; 16], [2; 16]],
        profile: SurvivalProfile {
            binding: [1; 16], items: [1, 2, 3, 4, 5, 6, 7],
            states: [0, 1, 2, 3, 4, 5].map(BlockState),
            tool_durability: [59, 131], stack_limit: 64, protected: vec![BlockState(6)],
        },
        ground_tick: 12,
        resident_ticks: [ResidentTickV2 { identity: [1; 16], actor_slot: 0, tick: 9 },
                         ResidentTickV2 { identity: [2; 16], actor_slot: 1, tick: 12 }],
    }
}

#[test]
fn builds_original_yard_with_exact_explicit_provenance() -> Result<(), String> {
    let input = input();
    let result = make_record(&input).map_err(|e| format!("{e:?}"))?;
    assert_eq!(result.policy, input.policy);
    assert_eq!(result.resident_ticks.as_slice(), input.resident_ticks.as_slice());
    assert_eq!(result.record.ground.tick, 12);
    assert_eq!(result.record.playable.world.entries.len(), 266);
    assert_eq!(result.record.ledger.source, MaterialUnits { wood: 32, stone: 6 });
    assert!(result.record.playable.actors.entries.iter().all(|a| a.inventory.iter().all(Option::is_none)));
    Ok(())
}

#[test]
fn refuses_invalid_provenance_and_mismatched_ticks() {
    let mut value = input();
    value.resident_ticks[1].tick = 13;
    assert!(matches!(make_record(&value), Err(FreshV2Error::Provenance)));
    value.resident_ticks[1].tick = 12;
    value.resident_ticks[1].actor_slot = 0;
    assert!(matches!(make_record(&value), Err(FreshV2Error::Provenance)));
    value.resident_ticks[1].actor_slot = 1;
    value.policy.scheduler_version = 0;
    assert!(matches!(make_record(&value), Err(FreshV2Error::Provenance)));
    value.policy.scheduler_version = 1;
    value.identities[1] = value.identities[0];
    assert!(matches!(make_record(&value), Err(FreshV2Error::InvalidInput)));
}
