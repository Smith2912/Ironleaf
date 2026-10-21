//! Independent original custody fixtures; no native IDs or live save bytes.
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_storage::{
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear},
    playable::{
        IdentityEntry, PlayableLimits, PlayableRecord, decode_playable_record,
        encode_playable_record,
    },
    resources::{StoredGroundItem, StoredGroundState},
    survival_record::*,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> SurvivalLimits {
    SurvivalLimits {
        maximum_bytes: 65536,
        maximum_ground_items: 16,
        maximum_tool_durability: 100,
        playable: PlayableLimits {
            maximum_bytes: 64000,
            maximum_identities: 1,
            world: SnapshotLimits {
                maximum_bytes: 16000,
                maximum_entries: 1024,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 2048,
                maximum_actors: 1,
                maximum_slots_per_actor: 42,
                maximum_total_slots: 42,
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
fn fixture() -> SurvivalRecord {
    SurvivalRecord {
        playable: PlayableRecord {
            world_id: [5; 16],
            world: ChunkSnapshot {
                position: ChunkPos { x: -1, z: 2 },
                default_state: BlockState(0),
                entries: vec![
                    (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(11)),
                    (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(12)),
                    (LocalBlockPos { x: 2, y: 0, z: 0 }, BlockState(16)),
                ],
            },
            actors: ActorRecord {
                entries: vec![StoredActor {
                    slot: 0,
                    revision: 7,
                    position: BlockPos {
                        x: -16,
                        y: 1,
                        z: 32,
                    },
                    maximum_stack_count: 64,
                    inventory: vec![None; 42],
                }],
            },
            identities: vec![IdentityEntry {
                key: [9; 16],
                slot: 0,
                revision: 7,
            }],
            motions: vec![],
            resources: None,
        },
        profile: SurvivalProfile {
            binding: [1; 16],
            items: [101, 102, 103, 104, 105, 106, 107],
            states: [0, 11, 12, 13, 14, 15].map(BlockState),
            tool_durability: [11, 19],
            stack_limit: 64,
            protected: vec![BlockState(16)],
        },
        ledger: SurvivalLedger {
            revision: 4,
            source: MaterialUnits { wood: 8, stone: 1 },
            destroyed: MaterialUnits::default(),
            tools: [ToolBudget::default(); 2],
        },
        table: [None; 9],
        ground: StoredGroundState {
            revision: 2,
            tick: 9,
            next_id: 1,
            entries: vec![],
        },
    }
}
fn rich() -> SurvivalRecord {
    let mut r = fixture();
    r.playable.actors.entries[0].inventory[0] = Some(stack(101, 2));
    r.playable.actors.entries[0].inventory[41] = Some(stack(104, 1));
    r.table[8] = Some(stack(103, 4));
    r.ground.entries.push(StoredGroundItem {
        id: 3,
        position: BlockPos {
            x: -15,
            y: 1,
            z: 32,
        },
        stack: stack(102, 3),
        available_at: 12,
    });
    r.ground.next_id = 4;
    r.ledger.source.wood = 42; // 8 world +16 logs +8 cursor table +4 sticks +6 ground.
    r
}
#[test]
fn complete_custody_roundtrip_and_literal_format_boundaries() -> Result<(), String> {
    let r = rich();
    let l = limits();
    let base = encode_playable_record(&r.playable, l.playable).map_err(show)?;
    let bytes = encode_survival_record(&r, l).map_err(show)?;
    assert_eq!(&bytes[..5], b"ILSR\x01");
    assert_eq!(&bytes[5..9], &(base.len() as u32).to_be_bytes());
    assert_eq!(&bytes[9..25], &[1; 16]);
    assert_eq!(&bytes[25..29], &101u32.to_be_bytes());
    assert_eq!(&bytes[77..85], &[0, 0, 0, 11, 0, 0, 0, 19]);
    assert_eq!(bytes[89], 1); // one explicitly protected state
    assert_eq!(&bytes[90..94], &16u32.to_be_bytes());
    assert!(bytes[94..122].iter().all(|&v| v == 0));
    assert_eq!(&bytes[122..130], &4u64.to_be_bytes());
    assert_eq!(&bytes[130..138], &42u64.to_be_bytes());
    assert_eq!(&bytes[250..254], &1u32.to_be_bytes()); // one ground item
    assert!(bytes[254..398].iter().all(|&v| v == 0)); // first eight empty table cells
    assert_eq!(bytes[398], 1);
    assert_eq!(&bytes[399..403], &103u32.to_be_bytes());
    assert_eq!(&bytes[416..416 + base.len()], &base);
    assert_eq!(bytes.len(), 416 + base.len() + 45);
    let decoded = decode_survival_record_for(&bytes, l, [5; 16], &r.profile).map_err(show)?;
    assert_eq!(decoded, r);
    assert_eq!(encode_survival_record(&decoded, l).map_err(show)?, bytes);
    assert_eq!(decoded.ground.tick, 9);
    assert_eq!(decoded.ground.entries[0].available_at, 12);
    Ok(())
}
#[test]
fn player_cursor_table_and_ground_each_count_once_and_never_refill() -> Result<(), String> {
    let r = rich();
    validate_survival_record(&r, limits()).map_err(show)?;
    for location in 0..4 {
        let mut bad = r.clone();
        match location {
            0 => bad.playable.actors.entries[0].inventory[0] = None,
            1 => bad.playable.actors.entries[0].inventory[41] = None,
            2 => bad.table[8] = None,
            _ => bad.ground.entries.clear(),
        }
        assert!(validate_survival_record(&bad, limits()).is_err());
    }
    let mut duplicate = r.clone();
    duplicate.table[0] = duplicate.table[8];
    assert!(validate_survival_record(&duplicate, limits()).is_err());
    let mut destroyed = r.clone();
    destroyed.table[8] = None;
    destroyed.ledger.destroyed.wood = 4;
    validate_survival_record(&destroyed, limits()).map_err(show)?;
    Ok(())
}
#[test]
fn per_type_tool_counts_and_wear_reject_aggregate_preserving_swaps() -> Result<(), String> {
    let mut r = rich();
    for (slot, item, damage, maximum) in [(1, 106, 3, 11), (2, 107, 4, 19)] {
        r.playable.actors.entries[0].inventory[slot] = Some(StoredStack {
            item,
            count: 1,
            wear: Some(StoredToolWear { damage, maximum }),
        });
    }
    r.ledger.source = MaterialUnits { wood: 52, stone: 4 };
    r.ledger.tools = [
        ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: 11,
            spent_wear: 3,
        },
        ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: 19,
            spent_wear: 4,
        },
    ];
    let good = encode_survival_record(&r, limits()).map_err(show)?;
    assert_eq!(decode_survival_record(&good, limits()).map_err(show)?, r);
    let mut swapped = r.clone();
    swapped.playable.actors.entries[0].inventory[1]
        .as_mut()
        .ok_or("wood")?
        .wear
        .as_mut()
        .ok_or("wear")?
        .damage = 4;
    swapped.playable.actors.entries[0].inventory[2]
        .as_mut()
        .ok_or("stone")?
        .wear
        .as_mut()
        .ok_or("wear")?
        .damage = 3;
    // Material and total damage7 are unchanged; each tool's ledger must still match.
    assert!(validate_survival_record(&swapped, limits()).is_err());
    let mut repaired = r.clone();
    repaired.ledger.tools[0].spent_wear = 2;
    assert!(validate_survival_record(&repaired, limits()).is_err());
    let mut broken = r.clone();
    broken.playable.actors.entries[0].inventory[1] = None;
    broken.ledger.destroyed.wood = 8;
    broken.ledger.tools[0].broken = 1;
    broken.ledger.tools[0].spent_wear = 11;
    validate_survival_record(&broken, limits()).map_err(show)?;
    broken.ledger.tools[0].broken = 0;
    assert!(validate_survival_record(&broken, limits()).is_err());
    let mut overflow = r;
    overflow.ledger.tools[0].issued = u64::MAX;
    assert!(validate_survival_record(&overflow, limits()).is_err());
    Ok(())
}
#[test]
fn malformed_lengths_tags_profiles_and_every_truncation_refuse() -> Result<(), String> {
    let bytes = encode_survival_record(&rich(), limits()).map_err(show)?;
    for end in 0..bytes.len() {
        assert!(
            decode_survival_record(&bytes[..end], limits()).is_err(),
            "truncated at {end}"
        );
    }
    for (offset, value) in [(0, b'X'), (4, 2), (89, 9), (254, 2), (255, 1)] {
        let mut bad = bytes.clone();
        bad[offset] = value;
        assert!(
            decode_survival_record(&bad, limits()).is_err(),
            "accepted field {offset}"
        );
    }
    for range in [5..9, 250..254] {
        let mut bad = bytes.clone();
        bad[range].fill(255);
        assert!(decode_survival_record(&bad, limits()).is_err());
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(decode_survival_record(&trailing, limits()).is_err());
    let mut small = limits();
    small.maximum_ground_items = 0;
    assert!(decode_survival_record(&bytes, small).is_err());
    let mut small = limits();
    small.maximum_bytes = bytes.len() - 1;
    small.playable.maximum_bytes = small.maximum_bytes;
    assert!(decode_survival_record(&bytes, small).is_err());
    let mut max = limits();
    max.maximum_ground_items = 257;
    assert!(decode_survival_record(&bytes, max).is_err());
    Ok(())
}
#[test]
fn profile_world_and_legacy_mismatch_preserve_borrowed_bytes() -> Result<(), String> {
    let r = rich();
    let l = limits();
    let bytes = encode_survival_record(&r, l).map_err(show)?;
    let before = bytes.clone();
    let mut wrong = r.profile.clone();
    wrong.binding = [2; 16];
    assert!(matches!(
        decode_survival_record_for(&bytes, l, [5; 16], &wrong),
        Err(SurvivalError::ExpectedBinding)
    ));
    assert!(decode_survival_record_for(&bytes, l, [6; 16], &r.profile).is_err());
    let legacy = encode_playable_record(&r.playable, l.playable).map_err(show)?;
    assert!(decode_survival_record(&legacy, l).is_err());
    assert!(decode_playable_record(&bytes, l.playable).is_err());
    assert_eq!(
        encode_playable_record(
            &decode_playable_record(&legacy, l.playable).map_err(show)?,
            l.playable
        )
        .map_err(show)?,
        legacy
    );
    assert_eq!(bytes, before);
    Ok(())
}
#[test]
fn ground_identity_location_and_unknown_world_states_are_checked() -> Result<(), String> {
    let r = rich();
    let mut bad = r.clone();
    bad.ground.next_id = 3;
    assert!(validate_survival_record(&bad, limits()).is_err());
    let mut bad = r.clone();
    bad.ground.entries[0].position.x = 0;
    assert!(validate_survival_record(&bad, limits()).is_err());
    let mut bad = r.clone();
    bad.playable.world.entries[2].1 = BlockState(17);
    assert!(validate_survival_record(&bad, limits()).is_err());
    let mut bad = r.clone();
    bad.profile.protected.push(BlockState(11));
    assert!(validate_survival_record(&bad, limits()).is_err());
    let mut bad = r.clone();
    bad.profile.items[1] = 101;
    assert!(validate_survival_record(&bad, limits()).is_err());
    let mut bad = r.clone();
    bad.playable.actors.entries[0].inventory.pop();
    assert!(validate_survival_record(&bad, limits()).is_err());
    let mut bad = r;
    bad.table[8] = Some(StoredStack {
        item: 103,
        count: 4,
        wear: Some(StoredToolWear {
            damage: 0,
            maximum: 11,
        }),
    });
    assert!(validate_survival_record(&bad, limits()).is_err());
    Ok(())
}

#[test]
fn exact_midair_motion_and_caller_caps_survive_without_selecting_runtime_policy()
-> Result<(), String> {
    let mut record = rich();
    record
        .playable
        .motions
        .push(ironleaf_storage::playable::MotionEntry {
            slot: 0,
            revision: 7,
            position_bits: [-15.75_f64, 1.5, 32.25].map(f64::to_bits),
            vertical_velocity_bits: (-0.25_f64).to_bits(),
            flags: 8,
            jump_delay: 7,
        });
    let bytes = encode_survival_record(&record, limits()).map_err(show)?;
    let mut exact = limits();
    exact.maximum_bytes = bytes.len();
    exact.playable.maximum_bytes = bytes.len() - 461; // 416 header + one 45-byte drop.
    exact.maximum_ground_items = 1;
    exact.maximum_tool_durability = 19;
    assert_eq!(decode_survival_record(&bytes, exact).map_err(show)?, record);
    let mut too_small = exact;
    too_small.maximum_tool_durability = 18;
    assert!(decode_survival_record(&bytes, too_small).is_err());
    record.playable.motions[0].vertical_velocity_bits = f64::NAN.to_bits();
    assert!(encode_survival_record(&record, limits()).is_err());
    let mut overflow = rich();
    overflow.ledger.destroyed.wood = u64::MAX;
    overflow.ledger.source.wood = u64::MAX;
    assert!(validate_survival_record(&overflow, limits()).is_err());
    Ok(())
}
