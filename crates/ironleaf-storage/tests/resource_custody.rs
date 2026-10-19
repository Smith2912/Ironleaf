//! Original finite resource v3 vectors; no runtime or acquisition authority.
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear},
    playable::{
        IdentityEntry, MotionEntry, PlayableError, PlayableLimits, PlayableRecord,
        decode_playable_record, encode_playable_record, validate_encoded_playable_record,
        validate_playable_record,
    },
    resources::{
        ResourceRecordError, StoredGroundItem, StoredGroundState, StoredResourceLedger,
        StoredResourceProfile, StoredResources,
    },
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
const LIMITS: PlayableLimits = PlayableLimits {
    maximum_bytes: 65536,
    maximum_identities: 256,
    world: SnapshotLimits {
        maximum_bytes: 65536,
        maximum_entries: 4096,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 65536,
        maximum_actors: 256,
        maximum_slots_per_actor: 4096,
        maximum_total_slots: 4096,
    },
};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn plain(count: u32) -> StoredStack {
    StoredStack {
        item: 23,
        count,
        wear: None,
    }
}
fn tool(damage: u32) -> StoredStack {
    StoredStack {
        item: 24,
        count: 1,
        wear: Some(StoredToolWear {
            damage,
            maximum: 10,
        }),
    }
}
fn fixture() -> PlayableRecord {
    let mut inventory = vec![None; 42];
    inventory[0] = Some(plain(2));
    inventory[40] = Some(tool(3));
    inventory[41] = Some(plain(1));
    PlayableRecord {
        world_id: [6; 16],
        world: ChunkSnapshot {
            position: ChunkPos { x: -1, z: 1 },
            default_state: BlockState(0),
            entries: vec![(LocalBlockPos { x: 0, y: 1, z: 1 }, BlockState(9))],
        },
        actors: ActorRecord {
            entries: vec![StoredActor {
                slot: 7,
                revision: 12,
                position: BlockPos {
                    x: -15,
                    y: 1,
                    z: 18,
                },
                maximum_stack_count: 8,
                inventory,
            }],
        },
        identities: vec![IdentityEntry {
            key: [4; 16],
            slot: 7,
            revision: 12,
        }],
        motions: Vec::new(),
        resources: Some(StoredResources {
            profile: StoredResourceProfile {
                material: BlockState(9),
                resource: 23,
                resource_stack_limit: 8,
                tool: 24,
                tool_durability: 10,
            },
            ledger: StoredResourceLedger {
                revision: u64::MAX - 7,
                material_budget: 8,
                destroyed_material: 0,
                tool_budget: 2,
                spent_wear: 12,
                broken_tools: 0,
            },
            ground: StoredGroundState {
                revision: u64::MAX - 1,
                tick: u64::MAX - 4,
                next_id: u64::MAX,
                entries: vec![
                    StoredGroundItem {
                        id: 1,
                        position: BlockPos {
                            x: -16,
                            y: -2,
                            z: 16,
                        },
                        stack: plain(4),
                        available_at: u64::MAX,
                    },
                    StoredGroundItem {
                        id: 7,
                        position: BlockPos { x: -1, y: 3, z: 31 },
                        stack: tool(9),
                        available_at: 0,
                    },
                ],
            },
        }),
    }
}
fn resource_offset(bytes: &[u8]) -> Result<usize, String> {
    let mut legacy = fixture();
    legacy.resources = None;
    Ok(encode_playable_record(&legacy, LIMITS).map_err(show)?.len()
        + 4
        + if bytes[4] == 3 {
            0
        } else {
            return Err("not v3".into());
        })
}
#[test]
fn canonical_v3_literal_trailer_preserves_all_custody_and_replay_metadata() -> Result<(), String> {
    let record = fixture();
    let original = record.clone();
    let bytes = encode_playable_record(&record, LIMITS).map_err(show)?;
    let offset = resource_offset(&bytes)?;
    assert_eq!(bytes[4], 3);
    assert_eq!(&bytes[offset - 4..offset], &[0, 0, 0, 0]);
    let mut expected = vec![
        0, 0, 0, 9, 0, 0, 0, 23, 0, 0, 0, 8, 0, 0, 0, 24, 0, 0, 0, 10,
    ];
    for n in [
        u64::MAX - 7,
        8,
        0,
        2,
        12,
        0,
        u64::MAX - 1,
        u64::MAX - 4,
        u64::MAX,
    ] {
        expected.extend_from_slice(&n.to_be_bytes());
    }
    expected.extend_from_slice(&[0, 0, 0, 2]);
    // Independently specified id/XYZ/item/count/wear/availability fields.
    expected.extend_from_slice(&1u64.to_be_bytes());
    for n in [-16i32, -2, 16] {
        expected.extend_from_slice(&n.to_be_bytes());
    }
    expected.extend_from_slice(&[0, 0, 0, 23, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    expected.extend_from_slice(&u64::MAX.to_be_bytes());
    expected.extend_from_slice(&7u64.to_be_bytes());
    for n in [-1i32, 3, 31] {
        expected.extend_from_slice(&n.to_be_bytes());
    }
    expected.extend_from_slice(&[0, 0, 0, 24, 0, 0, 0, 1, 1, 0, 0, 0, 9, 0, 0, 0, 10]);
    expected.extend_from_slice(&0u64.to_be_bytes());
    assert_eq!(expected.len(), 96 + 2 * 45);
    assert_eq!(&bytes[offset..], expected);
    assert_eq!(
        validate_playable_record(&record, LIMITS).map_err(show)?,
        bytes.len()
    );
    assert_eq!(
        decode_playable_record(&bytes, LIMITS).map_err(show)?,
        record
    );
    assert_eq!(record, original);
    let mut bounded = LIMITS;
    bounded.maximum_bytes = bytes.len();
    assert_eq!(
        encode_playable_record(&record, bounded).map_err(show)?,
        bytes
    );
    bounded.maximum_bytes -= 1;
    assert_eq!(
        encode_playable_record(&record, bounded),
        Err(PlayableError::ByteLimit)
    );
    assert_eq!(
        decode_playable_record(&bytes, bounded),
        Err(PlayableError::ByteLimit)
    );
    Ok(())
}
#[test]
fn v1_v2_remain_exact_and_v3_with_motion_and_empty_ground_are_canonical() -> Result<(), String> {
    let mut record = fixture();
    record.resources = None;
    let v1 = encode_playable_record(&record, LIMITS).map_err(show)?;
    assert_eq!(v1[4], 1);
    assert_eq!(
        encode_playable_record(&decode_playable_record(&v1, LIMITS).map_err(show)?, LIMITS)
            .map_err(show)?,
        v1
    );
    record.motions.push(MotionEntry {
        slot: 7,
        revision: 12,
        position_bits: [(-14.5f64).to_bits(), 1f64.to_bits(), 18.5f64.to_bits()],
        vertical_velocity_bits: (-0f64).to_bits(),
        flags: 1,
    });
    let v2 = encode_playable_record(&record, LIMITS).map_err(show)?;
    assert_eq!(v2[4], 2);
    assert_eq!(
        encode_playable_record(&decode_playable_record(&v2, LIMITS).map_err(show)?, LIMITS)
            .map_err(show)?,
        v2
    );
    record.resources = fixture().resources;
    let v3 = encode_playable_record(&record, LIMITS).map_err(show)?;
    assert_eq!(v3[4], 3);
    assert_eq!(decode_playable_record(&v3, LIMITS).map_err(show)?, record);
    let mut record = fixture();
    let resource = record.resources.as_mut().ok_or("resources")?;
    resource.ground.entries.clear();
    resource.ground.next_id = 1;
    resource.ledger.material_budget = 4;
    resource.ledger.tool_budget = 1;
    resource.ledger.spent_wear = 3;
    // Both legacy and new cursor shapes remain explicit, with no role relabeling.
    record.actors.entries[0].inventory.swap(36, 41);
    record.actors.entries[0].inventory.swap(35, 40);
    record.actors.entries[0].inventory.truncate(37);
    let bytes = encode_playable_record(&record, LIMITS).map_err(show)?;
    assert_eq!(
        decode_playable_record(&bytes, LIMITS).map_err(show)?,
        record
    );
    Ok(())
}
#[test]
fn every_truncated_prefix_trailing_and_missing_v3_section_refuse_without_input_mutation()
-> Result<(), String> {
    let bytes = encode_playable_record(&fixture(), LIMITS).map_err(show)?;
    for end in 0..bytes.len() {
        let borrowed = &bytes[..end];
        let before = borrowed.to_vec();
        assert!(
            validate_encoded_playable_record(borrowed, LIMITS).is_err(),
            "prefix {end}"
        );
        assert!(
            decode_playable_record(borrowed, LIMITS).is_err(),
            "prefix {end}"
        );
        assert_eq!(borrowed, before);
    }
    let mut bad = bytes.clone();
    bad.push(0);
    assert!(decode_playable_record(&bad, LIMITS).is_err());
    let offset = resource_offset(&bytes)?;
    for end in [offset - 4, offset, offset + 95] {
        assert!(decode_playable_record(&bytes[..end], LIMITS).is_err());
    }
    let mut bad = bytes;
    bad[4] = 4;
    assert_eq!(
        decode_playable_record(&bad, LIMITS),
        Err(PlayableError::UnsupportedVersion(4))
    );
    Ok(())
}
#[test]
fn typed_profiles_stacks_shapes_ids_chunks_and_budget_equations_refuse() -> Result<(), String> {
    for case in 0..31 {
        let mut record = fixture();
        let resources = record.resources.as_mut().ok_or("resources")?;
        match case {
            0 => resources.profile.resource = 0,
            1 => resources.profile.tool = 0,
            2 => resources.profile.tool = 23,
            3 => resources.profile.resource_stack_limit = 0,
            4 => resources.profile.tool_durability = 0,
            5 => resources.profile.material = BlockState(0),
            6 => resources.ground.next_id = 0,
            7 => resources.ground.entries[0].id = 0,
            8 => resources.ground.entries[0].id = u64::MAX,
            9 => resources.ground.entries[1].id = 1,
            10 => resources.ground.entries.swap(0, 1),
            11 => resources.ground.entries[0].position.x = 0,
            12 => resources.ground.entries[0].stack.item = 999,
            13 => resources.ground.entries[0].stack.count = 0,
            14 => resources.ground.entries[0].stack.count = 9,
            15 => {
                resources.ground.entries[0].stack.wear = Some(StoredToolWear {
                    damage: 1,
                    maximum: 10,
                })
            }
            16 => resources.ground.entries[1].stack.wear = None,
            17 => resources.ground.entries[1].stack.count = 2,
            18 => {
                resources.ground.entries[1].stack.wear = Some(StoredToolWear {
                    damage: 10,
                    maximum: 10,
                })
            }
            19 => {
                resources.ground.entries[1].stack.wear = Some(StoredToolWear {
                    damage: 1,
                    maximum: 11,
                })
            }
            20 => resources.ledger.material_budget += 1,
            21 => resources.ledger.destroyed_material += 1,
            22 => resources.ledger.tool_budget += 1,
            23 => resources.ledger.broken_tools += 1,
            24 => resources.ledger.spent_wear += 1,
            25 => resources.ledger.tool_budget = u64::MAX,
            26 => record.actors.entries[0].inventory.truncate(36),
            27 => record.actors.entries[0].maximum_stack_count = 9,
            28 => {
                record.actors.entries[0].inventory[41] = Some(StoredStack {
                    item: 999,
                    count: 1,
                    wear: None,
                })
            }
            29 => {
                record.actors.entries.clear();
                record.identities.clear();
            }
            _ => {
                let mut actor = record.actors.entries[0].clone();
                actor.slot = 8;
                record.actors.entries.push(actor);
                record.identities.push(IdentityEntry {
                    key: [5; 16],
                    slot: 8,
                    revision: 12,
                });
            }
        }
        let before = record.clone();
        assert!(
            validate_playable_record(&record, LIMITS).is_err(),
            "case {case}"
        );
        assert!(
            encode_playable_record(&record, LIMITS).is_err(),
            "case {case}"
        );
        assert_eq!(record, before);
    }
    Ok(())
}
#[test]
fn encoded_resource_fields_are_scanned_before_any_decode_staging() -> Result<(), String> {
    let bytes = encode_playable_record(&fixture(), LIMITS).map_err(show)?;
    let offset = resource_offset(&bytes)?;
    // Every constrained profile/counter/ID/stack field, including canonical plain padding.
    let cases: [(usize, &[u8]); 21] = [
        (0, &[0, 0, 0, 0]),
        (4, &[0, 0, 0, 0]),
        (8, &[0, 0, 0, 0]),
        (12, &[0, 0, 0, 23]),
        (16, &[0, 0, 0, 0]),
        (28, &9u64.to_be_bytes()),
        (36, &1u64.to_be_bytes()),
        (44, &3u64.to_be_bytes()),
        (52, &13u64.to_be_bytes()),
        (60, &1u64.to_be_bytes()),
        (84, &0u64.to_be_bytes()),
        (92, &257u32.to_be_bytes()),
        (96, &0u64.to_be_bytes()),
        (104, &0i32.to_be_bytes()),
        (116, &999u32.to_be_bytes()),
        (120, &0u32.to_be_bytes()),
        (124, &[2]),
        (125, &1u32.to_be_bytes()),
        (129, &1u32.to_be_bytes()),
        (141, &1u64.to_be_bytes()),
        (169, &[0]),
    ];
    for (at, value) in cases {
        let mut bad = bytes.clone();
        bad[offset + at..offset + at + value.len()].copy_from_slice(value);
        let before = bad.clone();
        assert!(
            validate_encoded_playable_record(&bad, LIMITS).is_err(),
            "offset {at}"
        );
        assert!(decode_playable_record(&bad, LIMITS).is_err(), "offset {at}");
        assert_eq!(bad, before);
    }
    Ok(())
}
#[test]
fn ground_cap_and_checked_arithmetic_apply_to_complete_records() -> Result<(), String> {
    let mut record = fixture();
    let r = record.resources.as_mut().ok_or("resources")?;
    r.ground.entries = (1..=256)
        .map(|id| StoredGroundItem {
            id,
            position: BlockPos {
                x: -16,
                y: 1,
                z: 16,
            },
            stack: plain(8),
            available_at: id,
        })
        .collect();
    r.ground.next_id = 257;
    r.ledger.material_budget = 2052;
    r.ledger.tool_budget = 1;
    r.ledger.spent_wear = 3;
    let bytes = encode_playable_record(&record, LIMITS).map_err(show)?;
    assert_eq!(
        decode_playable_record(&bytes, LIMITS).map_err(show)?,
        record
    );
    let r = record.resources.as_mut().ok_or("resources")?;
    r.ground.entries.push(StoredGroundItem {
        id: 257,
        position: BlockPos {
            x: -16,
            y: 1,
            z: 16,
        },
        stack: plain(1),
        available_at: 0,
    });
    r.ground.next_id = 258;
    r.ledger.material_budget += 1;
    assert_eq!(
        validate_playable_record(&record, LIMITS),
        Err(PlayableError::Resources(ResourceRecordError::GroundLimit))
    );
    let mut record = fixture();
    record
        .resources
        .as_mut()
        .ok_or("resources")?
        .ledger
        .destroyed_material = u64::MAX;
    assert_eq!(
        validate_playable_record(&record, LIMITS),
        Err(PlayableError::Resources(
            ResourceRecordError::ArithmeticOverflow
        ))
    );
    Ok(())
}

#[test]
fn opaque_zero_item_identity_is_preserved_for_either_distinct_profile_role() -> Result<(), String> {
    for zero_role in [23, 24] {
        let mut record = fixture();
        let resource = record.resources.as_mut().ok_or("resources")?;
        if zero_role == 23 {
            resource.profile.resource = 0;
        } else {
            resource.profile.tool = 0;
        }
        for item in &mut resource.ground.entries {
            if item.stack.item == zero_role {
                item.stack.item = 0;
            }
        }
        for stack in record.actors.entries[0].inventory.iter_mut().flatten() {
            if stack.item == zero_role {
                stack.item = 0;
            }
        }
        let bytes = encode_playable_record(&record, LIMITS).map_err(show)?;
        assert_eq!(
            decode_playable_record(&bytes, LIMITS).map_err(show)?,
            record
        );
    }
    Ok(())
}
