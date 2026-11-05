//! Original inactive shared-alpha record fixtures; no host IO or native facts.
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear},
    playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    shared_alpha_record::*,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};

fn limits() -> SurvivalLimits {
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
fn stack(item: u32, count: u32) -> StoredStack {
    StoredStack {
        item,
        count,
        wear: None,
    }
}
fn tool(item: u32, damage: u32, maximum: u32) -> StoredStack {
    StoredStack {
        item,
        count: 1,
        wear: Some(StoredToolWear { damage, maximum }),
    }
}
fn fixture() -> SharedAlphaRecord {
    let mut a = vec![None; 42];
    a[41] = Some(stack(103, 2));
    a[0] = Some(tool(106, 1, 11));
    let mut b = vec![None; 42];
    b[0] = Some(tool(107, 2, 19));
    let actor = |slot, inventory| StoredActor {
        slot,
        revision: 7,
        position: BlockPos { x: 0, y: 1, z: 0 },
        maximum_stack_count: 64,
        inventory,
    };
    let motion = |slot| MotionEntry {
        slot,
        revision: 7,
        position_bits: [0.5f64.to_bits(), 1f64.to_bits(), 0.5f64.to_bits()],
        vertical_velocity_bits: 0f64.to_bits(),
        jump_delay: 0,
        flags: 1,
    };
    let mut table = [None; 9];
    table[0] = Some(stack(102, 2));
    SharedAlphaRecord {
        playable: PlayableRecord {
            world_id: [5; 16],
            world: ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![
                    (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(11)),
                    (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(12)),
                ],
            },
            actors: ActorRecord {
                entries: vec![actor(0, a), actor(1, b)],
            },
            identities: vec![
                IdentityEntry {
                    key: [1; 16],
                    slot: 0,
                    revision: 7,
                },
                IdentityEntry {
                    key: [2; 16],
                    slot: 1,
                    revision: 7,
                },
            ],
            motions: vec![motion(0), motion(1)],
            resources: None,
        },
        profile: SurvivalProfile {
            binding: [1; 16],
            items: [101, 102, 103, 104, 105, 106, 107],
            states: [0, 11, 12, 13, 14, 15].map(BlockState),
            tool_durability: [11, 19],
            stack_limit: 64,
            protected: vec![],
        },
        ledger: SurvivalLedger {
            revision: 4,
            source: MaterialUnits { wood: 24, stone: 4 },
            destroyed: MaterialUnits::default(),
            tools: [
                ToolBudget {
                    issued: 1,
                    broken: 0,
                    issued_wear: 11,
                    spent_wear: 1,
                },
                ToolBudget {
                    issued: 1,
                    broken: 0,
                    issued_wear: 19,
                    spent_wear: 2,
                },
            ],
        },
        table,
        table_owner: Some([1; 16]),
        ground: StoredGroundState {
            revision: 2,
            tick: 9,
            next_id: 1,
            entries: vec![],
        },
    }
}
#[test]
fn two_actor_cursor_table_and_wear_roundtrip() -> Result<(), String> {
    let record = fixture();
    let encoded = encode_shared_alpha_record(&record, limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(&encoded[..5], b"ILSA\x01");
    let decoded = decode_shared_alpha_record(&encoded, limits()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(decoded, record);
    assert_eq!(
        encode_shared_alpha_record(&decoded, limits()).map_err(|e| format!("{e:?}"))?,
        encoded
    );
    Ok(())
}
#[test]
fn custody_tamper_and_cross_type_offsets_refuse() {
    let mut record = fixture();
    record.playable.actors.entries[1].inventory[41] =
        record.playable.actors.entries[0].inventory[41];
    assert!(validate_shared_alpha_record(&record, limits()).is_err());
    let mut record = fixture();
    record.ledger.tools[0].spent_wear += 1;
    record.ledger.tools[1].spent_wear -= 1;
    assert!(validate_shared_alpha_record(&record, limits()).is_err());
    let mut record = fixture();
    record.table_owner = Some([3; 16]);
    assert!(validate_shared_alpha_record(&record, limits()).is_err());
    let mut record = fixture();
    record.ledger.source.wood = u64::MAX;
    record.ledger.destroyed.wood = u64::MAX;
    assert!(validate_shared_alpha_record(&record, limits()).is_err());
    let mut record = fixture();
    record.playable.identities[1].key = [1; 16];
    assert!(validate_shared_alpha_record(&record, limits()).is_err());
}
#[test]
fn malformed_truncated_and_wrong_version_refuse() -> Result<(), String> {
    let bytes = encode_shared_alpha_record(&fixture(), limits()).map_err(|e| format!("{e:?}"))?;
    for end in 0..bytes.len() {
        assert!(decode_shared_alpha_record(&bytes[..end], limits()).is_err());
    }
    let mut extra = bytes.clone();
    extra.push(0);
    assert!(decode_shared_alpha_record(&extra, limits()).is_err());
    let mut bad = bytes.clone();
    bad[3] = b'R';
    assert!(decode_shared_alpha_record(&bad, limits()).is_err());
    let mut bad = bytes.clone();
    bad[4] = 2;
    assert!(decode_shared_alpha_record(&bad, limits()).is_err());
    let mut bad = bytes;
    bad[250..254].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(decode_shared_alpha_record(&bad, limits()).is_err());
    Ok(())
}

#[test]
fn ground_once_and_owner_associations_are_validated() {
    use ironleaf_storage::resources::StoredGroundItem;
    let mut r = fixture();
    r.ground.next_id = 2;
    r.ground.entries.push(StoredGroundItem {
        id: 1,
        position: BlockPos { x: 1, y: 1, z: 1 },
        stack: stack(103, 2),
        available_at: 0,
    });
    r.ledger.source.wood += 2;
    assert!(validate_shared_alpha_record(&r, limits()).is_ok());
    let mut duplicate = r.clone();
    duplicate.ground.entries.push(duplicate.ground.entries[0]);
    assert!(validate_shared_alpha_record(&duplicate, limits()).is_err());
    let mut outside = r.clone();
    outside.ground.entries[0].position.x = 16;
    assert!(validate_shared_alpha_record(&outside, limits()).is_err());
    let mut no_owner = r.clone();
    no_owner.table_owner = None;
    assert!(validate_shared_alpha_record(&no_owner, limits()).is_err());
    let mut empty = r.clone();
    empty.table = [None; 9];
    empty.ledger.source.wood -= 4;
    assert!(validate_shared_alpha_record(&empty, limits()).is_err());
    empty.table_owner = None;
    assert!(validate_shared_alpha_record(&empty, limits()).is_ok());
    let mut stale = r.clone();
    stale.playable.motions[1].revision += 1;
    assert!(validate_shared_alpha_record(&stale, limits()).is_err());
    let mut stale = r;
    stale.playable.identities[1].revision += 1;
    assert!(validate_shared_alpha_record(&stale, limits()).is_err());
}
#[test]
fn late_ground_corruption_and_table_owner_encoding_are_refused() -> Result<(), String> {
    use ironleaf_storage::resources::StoredGroundItem;
    let mut record = fixture();
    record.ground.next_id = 2;
    record.ground.entries.push(StoredGroundItem {
        id: 1,
        position: BlockPos { x: 1, y: 1, z: 1 },
        stack: stack(103, 2),
        available_at: 0,
    });
    record.ledger.source.wood += 2;
    let bytes = encode_shared_alpha_record(&record, limits()).map_err(|e| format!("{e:?}"))?;
    assert!(decode_shared_alpha_record(&bytes, limits()).is_ok());
    let mut wrong_chunk = bytes.clone();
    let ground = wrong_chunk.len() - 45;
    wrong_chunk[ground + 8..ground + 12].copy_from_slice(&16i32.to_be_bytes());
    assert!(decode_shared_alpha_record(&wrong_chunk, limits()).is_err());
    let mut owner = bytes;
    owner[254] = 0;
    assert!(decode_shared_alpha_record(&owner, limits()).is_err());
    Ok(())
}

#[test]
fn typed_and_encoded_tamper_refuse_without_cross_type_offsets() -> Result<(), String> {
    let record = fixture();
    let bytes = encode_shared_alpha_record(&record, limits()).map_err(|e| format!("{e:?}"))?;
    // Nonempty table owner cannot be null, in either typed or raw form.
    let mut typed = record.clone();
    typed.table_owner = None;
    assert!(validate_shared_alpha_record(&typed, limits()).is_err());
    let mut raw = bytes.clone();
    raw[254..271].fill(0);
    assert!(decode_shared_alpha_record(&raw, limits()).is_err());
    // The first inventory pickaxe has max wear 11. Forging its maximum
    // must refuse even if the generic ILPR encoding remains structurally valid.
    let mut pattern = vec![1u8];
    pattern.extend_from_slice(&106u32.to_be_bytes());
    pattern.extend_from_slice(&1u32.to_be_bytes());
    pattern.push(1);
    pattern.extend_from_slice(&1u32.to_be_bytes());
    pattern.extend_from_slice(&11u32.to_be_bytes());
    let offset = bytes
        .windows(pattern.len())
        .position(|w| w == pattern)
        .ok_or("tool pattern")?;
    let mut raw = bytes.clone();
    raw[offset + 14..offset + 18].copy_from_slice(&19u32.to_be_bytes());
    assert!(decode_shared_alpha_record(&raw, limits()).is_err());
    let mut typed = record.clone();
    typed.playable.actors.entries[0].inventory[0] = Some(tool(106, 1, 19));
    assert!(validate_shared_alpha_record(&typed, limits()).is_err());
    // Checked budget arithmetic rejects attempted overflow in both directions.
    let mut typed = record;
    typed.ledger.destroyed.wood = u64::MAX;
    assert!(validate_shared_alpha_record(&typed, limits()).is_err());
    let mut raw = bytes;
    raw[146..154].copy_from_slice(&u64::MAX.to_be_bytes());
    assert!(decode_shared_alpha_record(&raw, limits()).is_err());
    Ok(())
}

#[test]
fn explicit_world_and_profile_binding_is_required_without_mutating_input() -> Result<(), String> {
    let record = fixture();
    let bytes =
        encode_shared_alpha_record(&record, limits()).map_err(|error| format!("{error:?}"))?;
    let original = bytes.clone();
    let decoded =
        decode_shared_alpha_record_for(&bytes, limits(), record.playable.world_id, &record.profile)
            .map_err(|error| format!("{error:?}"))?;
    assert_eq!(decoded, record);
    assert_eq!(bytes, original);

    assert!(matches!(
        decode_shared_alpha_record_for(&bytes, limits(), [99; 16], &record.profile),
        Err(SurvivalError::ExpectedBinding)
    ));
    assert_eq!(bytes, original);

    let mut other_profile = record.profile.clone();
    other_profile.binding = [99; 16];
    assert!(matches!(
        decode_shared_alpha_record_for(&bytes, limits(), record.playable.world_id, &other_profile),
        Err(SurvivalError::ExpectedBinding)
    ));
    assert_eq!(bytes, original);
    Ok(())
}
