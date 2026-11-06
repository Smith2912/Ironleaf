use super::*;
use ironleaf_model::BlockState;
use ironleaf_storage::shared_alpha_record::MaterialUnits;
use ironleaf_storage::shared_alpha_v2::{AlphaBiomeV2, AlphaDimensionV2, OriginalGenerationV2};

fn input() -> FreshV2Input {
    FreshV2Input {
        policy: AlphaWorldPolicyV2 {
            world_id: [5; 16],
            policy_id: [6; 16],
            protocol_version: 777,
            dimension: AlphaDimensionV2::Overworld,
            biome: AlphaBiomeV2::Plains,
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            height: 384,
            sea_level: 63,
            join_seed: 7,
            generation_kind: OriginalGenerationV2::FixedYardV1,
            generation_seed: None,
            generation_settings: [8; 32],
            motion_profile_bits: [0.42f64, 0.08, 0.98, 1.2].map(f64::to_bits),
            scheduler_version: 1,
        },
        identities: [[1; 16], [2; 16]],
        profile: SurvivalProfile {
            binding: [1; 16],
            items: [1, 2, 3, 4, 5, 6, 7],
            states: [0, 1, 2, 3, 4, 5].map(BlockState),
            tool_durability: [59, 131],
            stack_limit: 64,
            protected: vec![BlockState(6)],
        },
        ground_tick: 12,
        resident_ticks: [
            ResidentTickV2 {
                identity: [1; 16],
                actor_slot: 0,
                tick: 9,
            },
            ResidentTickV2 {
                identity: [2; 16],
                actor_slot: 1,
                tick: 12,
            },
        ],
    }
}

#[test]
fn builds_original_yard_with_exact_explicit_provenance() -> Result<(), String> {
    let input = input();
    let result = make_record(&input).map_err(|e| format!("{e:?}"))?;
    assert_eq!(result.policy, input.policy);
    assert_eq!(
        result.resident_ticks.as_slice(),
        input.resident_ticks.as_slice()
    );
    assert_eq!(result.record.ground.tick, 12);
    assert_eq!(result.record.playable.world.entries.len(), 266);
    assert_eq!(
        result.record.ledger.source,
        MaterialUnits { wood: 32, stone: 6 }
    );
    assert!(
        result
            .record
            .playable
            .actors
            .entries
            .iter()
            .all(|a| a.inventory.iter().all(Option::is_none))
    );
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
    assert!(matches!(
        make_record(&value),
        Err(FreshV2Error::Yard(FreshError::InvalidInput))
    ));
}

#[cfg(unix)]
mod store {
    use super::*;
    use ironleaf_storage::{
        RecordLimits,
        host::shared_alpha::{
            SharedBinding, SharedOpenInputs,
            shared_alpha_v2::{SharedV2Inputs, open_fresh_v2},
        },
    };
    use std::{
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(1);
    fn root() -> Result<PathBuf, String> {
        let path = std::env::temp_dir().join(format!(
            "ironleaf-fresh-v2-init-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }
    fn inputs(root: PathBuf, input: &FreshV2Input) -> Result<SharedV2Inputs, String> {
        let value = make_record(input).map_err(|e| format!("{e:?}"))?;
        let r = value.record;
        let protected_positions = r
            .playable
            .world
            .entries
            .iter()
            .copied()
            .filter(|(_, state)| r.profile.protected.contains(state))
            .collect();
        Ok(SharedV2Inputs {
            shared: SharedOpenInputs {
                root,
                protected_roots: vec![],
                host_limits: RecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_entries: 4096,
                },
                record_limits: shared_fresh_initializer::limits(),
                binding: SharedBinding {
                    world_id: r.playable.world_id,
                    identities: input.identities.to_vec(),
                    chunk: r.playable.world.position,
                    profile: r.profile,
                    source: r.ledger.source,
                    protected_positions,
                },
            },
            policy: input.policy.clone(),
        })
    }
    fn cleanup(root: &Path, target: bool) -> Result<(), String> {
        std::fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| e.to_string())?;
        if target {
            std::fs::remove_file(root.join("shared-alpha.ilxf")).map_err(|e| e.to_string())?;
        }
        std::fs::remove_dir(root).map_err(|e| e.to_string())
    }
    #[test]
    fn actual_store_preflight_retains_exact_input_then_initializes() -> Result<(), String> {
        let root = root()?;
        let original = input();
        let fresh =
            open_fresh_v2(inputs(root.clone(), &original)?).map_err(|e| format!("{e:?}"))?;
        let mut invalid = input();
        invalid.resident_ticks[1].tick = 13;
        let fresh = match initialize(fresh, invalid) {
            Err(FreshV2Failure::Preflight(failure)) => {
                assert_eq!(failure.input.resident_ticks[1].tick, 13);
                assert!(matches!(failure.error, FreshV2Error::Provenance));
                failure.fresh
            }
            _ => return Err("preflight did not retain fresh store".into()),
        };
        assert!(!root.join("shared-alpha.ilxf").exists());
        let owner = initialize(fresh, original).map_err(|_| "initialization refused")?;
        assert_eq!(owner.generation(), 1);
        assert_eq!(owner.player_count(), 2);
        assert!(owner.is_unactivated());
        drop(owner);
        assert!(root.join(".ironleaf-writer.lock").is_file());
        cleanup(&root, true)
    }
    #[test]
    fn actual_store_policy_refusal_preserves_input_and_proposed_record() -> Result<(), String> {
        let root = root()?;
        let bound = input();
        let fresh = open_fresh_v2(inputs(root.clone(), &bound)?).map_err(|e| format!("{e:?}"))?;
        let mut proposed = input();
        proposed.policy.join_seed += 1;
        let expected = make_record(&proposed).map_err(|e| format!("{e:?}"))?;
        let failure = match initialize(fresh, proposed) {
            Err(FreshV2Failure::Storage(failure)) => failure,
            _ => return Err("storage mismatch accepted".into()),
        };
        assert_eq!(failure.input.policy, expected.policy);
        assert_eq!(failure.failure.proposed(), &expected);
        assert!(!root.join("shared-alpha.ilxf").exists());
        drop(failure);
        assert!(root.join(".ironleaf-writer.lock").is_file());
        cleanup(&root, false)
    }
}
