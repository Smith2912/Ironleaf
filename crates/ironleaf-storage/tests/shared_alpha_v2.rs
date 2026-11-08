use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor},
    playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    shared_alpha_record::{
        MaterialUnits, SharedAlphaRecord, SurvivalLedger, SurvivalLimits, SurvivalProfile,
        ToolBudget,
    },
    shared_alpha_v2::{
        AlphaBiomeV2, AlphaDimensionV2, AlphaWorldPolicyV2, OriginalGenerationV2, ResidentTickV2,
        SharedAlphaRecordV2, decode_v2, encode_v2, validate_v2,
    },
};
use ironleaf_world::{ChunkSnapshot, snapshot::SnapshotLimits};

pub fn limits() -> SurvivalLimits {
    SurvivalLimits {
        maximum_bytes: 65536,
        maximum_ground_items: 16,
        maximum_tool_durability: 100,
        playable: PlayableLimits {
            maximum_bytes: 64000,
            maximum_identities: 2,
            world: SnapshotLimits {
                maximum_bytes: 16000,
                maximum_entries: 1024,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 4096,
                maximum_actors: 2,
                maximum_slots_per_actor: 42,
                maximum_total_slots: 84,
            },
        },
    }
}
pub fn fixture() -> SharedAlphaRecordV2 {
    let profile = SurvivalProfile {
        binding: [1; 16],
        items: [101, 102, 103, 104, 105, 106, 107],
        states: [0, 11, 12, 13, 14, 15].map(BlockState),
        tool_durability: [11, 19],
        stack_limit: 64,
        protected: vec![],
    };
    SharedAlphaRecordV2 {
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
        resident_ticks: vec![ResidentTickV2 {
            identity: [1; 16],
            actor_slot: 0,
            tick: 9,
        }],
        record: SharedAlphaRecord {
            playable: PlayableRecord {
                world_id: [5; 16],
                world: ChunkSnapshot {
                    position: ChunkPos { x: 0, z: 0 },
                    default_state: BlockState(0),
                    entries: vec![],
                },
                actors: ActorRecord {
                    entries: vec![StoredActor {
                        slot: 0,
                        revision: 0,
                        position: BlockPos { x: 0, y: 1, z: 0 },
                        maximum_stack_count: 64,
                        inventory: vec![None; 42],
                    }],
                },
                identities: vec![IdentityEntry {
                    key: [1; 16],
                    slot: 0,
                    revision: 0,
                }],
                motions: vec![MotionEntry {
                    slot: 0,
                    revision: 0,
                    position_bits: [0.5f64.to_bits(), 1f64.to_bits(), 0.5f64.to_bits()],
                    vertical_velocity_bits: 0f64.to_bits(),
                    flags: 1,
                    jump_delay: 0,
                }],
                resources: None,
            },
            profile,
            ledger: SurvivalLedger {
                revision: 0,
                source: MaterialUnits::default(),
                destroyed: MaterialUnits::default(),
                tools: [ToolBudget::default(); 2],
            },
            table: [None; 9],
            table_owner: None,
            ground: StoredGroundState {
                revision: 0,
                tick: 9,
                next_id: 1,
                entries: vec![],
            },
        },
    }
}
#[test]
fn v2_roundtrip_and_explicit_identity_tick_policy_refusals() -> Result<(), String> {
    let value = fixture();
    let encoded = encode_v2(&value, limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        decode_v2(&encoded, limits()).map_err(|e| format!("{e:?}"))?,
        value
    );
    assert!(decode_v2(&encoded[..encoded.len() - 1], limits()).is_err());
    assert!(decode_v2(b"ILSA\x01", limits()).is_err());
    let mut bad = value.clone();
    bad.resident_ticks[0].tick = 10;
    assert!(validate_v2(&bad, limits()).is_err());
    bad = value.clone();
    bad.resident_ticks[0].identity = [2; 16];
    assert!(validate_v2(&bad, limits()).is_err());
    bad = value.clone();
    bad.policy.motion_profile_bits[0] = f64::NAN.to_bits();
    assert!(validate_v2(&bad, limits()).is_err());
    bad = value;
    bad.policy.world_id = [9; 16];
    assert!(validate_v2(&bad, limits()).is_err());
    Ok(())
}

#[test]
fn v2_two_resident_order_and_outer_encoding_budget_refuse_without_rewriting() -> Result<(), String>
{
    use ironleaf_storage::shared_alpha_v2::AlphaV2Error;

    let mut value = fixture();
    let mut second = value.record.playable.actors.entries[0].clone();
    second.slot = 1;
    value.record.playable.actors.entries.push(second);
    value.record.playable.identities.push(IdentityEntry {
        key: [2; 16],
        slot: 1,
        revision: 0,
    });
    let mut motion = value.record.playable.motions[0];
    motion.slot = 1;
    value.record.playable.motions.push(motion);
    value.resident_ticks.push(ResidentTickV2 {
        identity: [2; 16],
        actor_slot: 1,
        tick: 8,
    });
    let encoded = encode_v2(&value, limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        decode_v2(&encoded, limits()).map_err(|e| format!("{e:?}"))?,
        value
    );
    let mut reordered = value.clone();
    reordered.resident_ticks.swap(0, 1);
    let retained = reordered.clone();
    assert!(matches!(
        encode_v2(&reordered, limits()),
        Err(AlphaV2Error::Identity)
    ));
    assert_eq!(reordered, retained);
    let mut limited = limits();
    limited.maximum_bytes = encoded.len() - 1;
    limited.playable.maximum_bytes = limited.maximum_bytes;
    // The complete inner v1 record fits; only the full V2 envelope exceeds
    // this budget. No partial inner record may substitute for the proposal.
    validate_v2(&value, limited).map_err(|e| format!("{e:?}"))?;
    let retained = value.clone();
    assert!(matches!(
        encode_v2(&value, limited),
        Err(AlphaV2Error::Limit)
    ));
    assert_eq!(value, retained);
    Ok(())
}
