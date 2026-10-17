//! Independent pure journal fixture source. Never execute helpers or test bodies here.
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::RootMode;
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{CommitReport, Durability},
    journal::{
        JournalError, JournalLimits, JournalMark, JournalPlan, JournalRecord, JournalRecordKind,
        decode_mark, decode_plan, encode_mark, encode_plan, envelope_generation, validate_mark,
        validate_plan,
    },
    write_chunk_record,
};
use ironleaf_world::ChunkSnapshot;

// Independent ILAF1 generation1 + ILAR1 empty actor record: 13 + 9 bytes.
const ACTORS: [u8; 22] = [
    b'I', b'L', b'A', b'F', 1, 0, 0, 0, 0, 0, 0, 0, 1, b'I', b'L', b'A', b'R', 1, 0, 0, 0, 0,
];
// ILJP1 header14 + Actors kind1/presence0/afterlen4 + envelope22 = 42.
const PLAN: [u8; 42] = [
    b'I', b'L', b'J', b'P', 1, 0, 0, 0, 0, 0, 0, 0, 7, 1, 1, 0, 0, 0, 0, 22, b'I', b'L', b'A',
    b'F', 1, 0, 0, 0, 0, 0, 0, 0, 1, b'I', b'L', b'A', b'R', 1, 0, 0, 0, 0,
];
// ILJM1 header9 + exact plan42 + count1 + generation8/durability0 = 61.
const MARK: [u8; 61] = [
    b'I', b'L', b'J', b'M', 1, 0, 0, 0, 42, b'I', b'L', b'J', b'P', 1, 0, 0, 0, 0, 0, 0, 0, 7, 1,
    1, 0, 0, 0, 0, 22, b'I', b'L', b'A', b'F', 1, 0, 0, 0, 0, 0, 0, 0, 1, b'I', b'L', b'A', b'R',
    1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0,
];
const LIMITS: JournalLimits = JournalLimits {
    maximum_plan_bytes: 1024,
    maximum_mark_bytes: 2048,
    maximum_retained_record_bytes: 1024,
    maximum_records: 3,
    chunk: RecordLimits {
        maximum_bytes: 512,
        maximum_entries: 4,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 512,
        maximum_actors: 2,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 4,
    },
};
fn plan(after: &[u8]) -> JournalPlan<'_> {
    JournalPlan {
        transaction: 7,
        records: vec![JournalRecord {
            kind: JournalRecordKind::Actors,
            before: None,
            after,
        }],
    }
}
fn receipt(generation: u64) -> CommitReport {
    CommitReport {
        generation,
        durability: Durability::DirectoryUnconfirmed,
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn chunk(position: ChunkPos) -> Result<Vec<u8>, String> {
    let snapshot = ChunkSnapshot {
        position,
        default_state: BlockState(0),
        entries: Vec::new(),
    };
    let mut body = [0; 512];
    let used = write_chunk_record(&snapshot, RootMode::NamedFile, LIMITS.chunk, &mut body)
        .map_err(show)?;
    let mut bytes = b"ILCF\x01".to_vec();
    bytes.extend_from_slice(&1u64.to_be_bytes());
    bytes.extend_from_slice(&body[..used]);
    Ok(bytes)
}

#[test]
fn literal_plan_and_mark_preserve_borrowed_exact_bytes_and_unconfirmed_receipts()
-> Result<(), JournalError> {
    assert_eq!(validate_plan(&plan(&ACTORS), LIMITS)?, 42);
    assert_eq!(encode_plan(&plan(&ACTORS), LIMITS)?, PLAN);
    let decoded = decode_plan(&PLAN, LIMITS)?;
    assert_eq!(decoded.transaction, 7);
    assert_eq!(decoded.records, plan(&ACTORS).records);
    assert_eq!(decoded.records[0].after.as_ptr(), PLAN[20..].as_ptr());
    let mark = JournalMark {
        plan_bytes: &PLAN,
        receipts: vec![receipt(1)],
    };
    assert_eq!(validate_mark(&mark, LIMITS)?, 61);
    assert_eq!(encode_mark(&mark, LIMITS)?, MARK);
    let decoded = decode_mark(&MARK, LIMITS)?;
    assert_eq!(decoded.plan_bytes, PLAN);
    assert_eq!(decoded.plan_bytes.as_ptr(), MARK[9..].as_ptr());
    assert_eq!(decoded.receipts, vec![receipt(1)]);
    assert_eq!(
        envelope_generation(JournalRecordKind::Actors, &ACTORS, LIMITS)?,
        1
    );
    Ok(())
}

#[test]
fn truncated_or_malformed_outer_structure_preserves_input() {
    for end in 0..PLAN.len() {
        assert!(decode_plan(&PLAN[..end], LIMITS).is_err());
    }
    for end in 0..MARK.len() {
        assert!(decode_mark(&MARK[..end], LIMITS).is_err());
    }
    for (offset, value, error) in [
        (0, b'X', JournalError::InvalidMagic),
        (4, 2, JournalError::UnsupportedVersion(2)),
        (14, 2, JournalError::InvalidKind(2)),
        (15, 2, JournalError::InvalidPresence(2)),
    ] {
        let mut input = PLAN;
        input[offset] = value;
        let before = input;
        assert_eq!(decode_plan(&input, LIMITS), Err(error));
        assert_eq!(input, before);
    }
    let mut zero = PLAN;
    zero[5..13].fill(0);
    assert_eq!(
        decode_plan(&zero, LIMITS),
        Err(JournalError::InvalidTransaction)
    );
    let mut huge = PLAN;
    huge[16..20].fill(255);
    assert!(decode_plan(&huge, LIMITS).is_err());
    let mut trailing = PLAN.to_vec();
    trailing.push(0);
    assert_eq!(
        decode_plan(&trailing, LIMITS),
        Err(JournalError::TrailingData)
    );
    let mut trailing = MARK.to_vec();
    trailing.push(0);
    assert_eq!(
        decode_mark(&trailing, LIMITS),
        Err(JournalError::TrailingData)
    );
}

#[test]
fn successors_record_order_and_coordinate_identity_are_validated() -> Result<(), String> {
    let mut after = ACTORS;
    after[5..13].copy_from_slice(&2u64.to_be_bytes());
    let mut next = plan(&after);
    next.records[0].before = Some(&ACTORS);
    assert_eq!(validate_plan(&next, LIMITS).map_err(show)?, 68);
    after[5..13].copy_from_slice(&3u64.to_be_bytes());
    let bad = JournalPlan {
        transaction: 7,
        records: vec![JournalRecord {
            kind: JournalRecordKind::Actors,
            before: Some(&ACTORS),
            after: &after,
        }],
    };
    assert_eq!(
        validate_plan(&bad, LIMITS),
        Err(JournalError::GenerationMismatch)
    );
    let mut exhausted = ACTORS;
    exhausted[5..13].fill(255);
    let overflow = JournalPlan {
        transaction: 7,
        records: vec![JournalRecord {
            kind: JournalRecordKind::Actors,
            before: Some(&exhausted),
            after: &ACTORS,
        }],
    };
    assert_eq!(
        validate_plan(&overflow, LIMITS),
        Err(JournalError::GenerationOverflow)
    );
    let mut zero = ACTORS;
    zero[5..13].fill(0);
    assert_eq!(
        validate_plan(&plan(&zero), LIMITS),
        Err(JournalError::InvalidEnvelope)
    );
    let duplicate = JournalPlan {
        transaction: 7,
        records: vec![plan(&ACTORS).records[0]; 2],
    };
    assert_eq!(
        validate_plan(&duplicate, LIMITS),
        Err(JournalError::DuplicateRecord)
    );
    let left = ChunkPos { x: -1, z: 0 };
    let right = ChunkPos { x: 0, z: 0 };
    let left_bytes = chunk(left)?;
    let right_bytes = chunk(right)?;
    let l = JournalRecord {
        kind: JournalRecordKind::Chunk(left),
        before: None,
        after: &left_bytes,
    };
    let r = JournalRecord {
        kind: JournalRecordKind::Chunk(right),
        before: None,
        after: &right_bytes,
    };
    let a = plan(&ACTORS).records[0];
    assert!(
        validate_plan(
            &JournalPlan {
                transaction: 7,
                records: vec![l, r, a]
            },
            LIMITS
        )
        .is_ok()
    );
    assert_eq!(
        validate_plan(
            &JournalPlan {
                transaction: 7,
                records: vec![r, l, a]
            },
            LIMITS
        ),
        Err(JournalError::NonCanonicalOrder)
    );
    assert_eq!(
        validate_plan(
            &JournalPlan {
                transaction: 7,
                records: vec![l, l, a]
            },
            LIMITS
        ),
        Err(JournalError::DuplicateRecord)
    );
    assert_eq!(
        validate_plan(
            &JournalPlan {
                transaction: 7,
                records: vec![l]
            },
            LIMITS
        ),
        Err(JournalError::MissingActors)
    );
    assert_eq!(
        validate_plan(
            &JournalPlan {
                transaction: 7,
                records: vec![a, l]
            },
            LIMITS
        ),
        Err(JournalError::NonCanonicalOrder)
    );
    assert_eq!(
        envelope_generation(JournalRecordKind::Chunk(right), &left_bytes, LIMITS),
        Err(JournalError::CoordinateMismatch)
    );
    Ok(())
}

#[test]
fn plan_mark_retention_record_and_nested_body_caps_are_independent() -> Result<(), JournalError> {
    let exact = JournalLimits {
        maximum_plan_bytes: 42,
        maximum_mark_bytes: 61,
        maximum_retained_record_bytes: 22,
        maximum_records: 1,
        ..LIMITS
    };
    decode_plan(&PLAN, exact)?;
    decode_mark(&MARK, exact)?;
    assert_eq!(
        decode_plan(
            &PLAN,
            JournalLimits {
                maximum_plan_bytes: 41,
                ..exact
            }
        ),
        Err(JournalError::ByteLimit)
    );
    assert_eq!(
        decode_mark(
            &MARK,
            JournalLimits {
                maximum_mark_bytes: 60,
                ..exact
            }
        ),
        Err(JournalError::ByteLimit)
    );
    assert_eq!(
        decode_plan(
            &PLAN,
            JournalLimits {
                maximum_retained_record_bytes: 21,
                ..exact
            }
        ),
        Err(JournalError::RetainedByteLimit)
    );
    assert_eq!(
        decode_plan(
            &PLAN,
            JournalLimits {
                maximum_records: 0,
                ..exact
            }
        ),
        Err(JournalError::RecordLimit)
    );
    assert_eq!(
        decode_plan(
            &PLAN,
            JournalLimits {
                actors: ActorRecordLimits {
                    maximum_bytes: 8,
                    ..LIMITS.actors
                },
                ..exact
            }
        ),
        Err(JournalError::ByteLimit)
    );
    let mut after = ACTORS;
    after[5..13].copy_from_slice(&2u64.to_be_bytes());
    let next = JournalPlan {
        transaction: 7,
        records: vec![JournalRecord {
            kind: JournalRecordKind::Actors,
            before: Some(&ACTORS),
            after: &after,
        }],
    };
    assert_eq!(
        validate_plan(
            &next,
            JournalLimits {
                maximum_retained_record_bytes: 43,
                ..LIMITS
            }
        ),
        Err(JournalError::RetainedByteLimit)
    );
    assert_eq!(
        validate_plan(
            &next,
            JournalLimits {
                maximum_retained_record_bytes: 44,
                ..LIMITS
            }
        )?,
        68
    );
    Ok(())
}

#[test]
fn mark_receipts_bind_next_generations_but_flags_remain_caller_assertions()
-> Result<(), JournalError> {
    for generation in [0, 2, u64::MAX] {
        assert_eq!(
            validate_mark(
                &JournalMark {
                    plan_bytes: &PLAN,
                    receipts: vec![receipt(generation)]
                },
                LIMITS
            ),
            Err(JournalError::ReceiptMismatch)
        );
    }
    assert_eq!(
        validate_mark(
            &JournalMark {
                plan_bytes: &PLAN,
                receipts: vec![receipt(1); 2]
            },
            LIMITS
        ),
        Err(JournalError::ReceiptMismatch)
    );
    assert_eq!(
        validate_mark(
            &JournalMark {
                plan_bytes: &PLAN,
                receipts: Vec::new()
            },
            LIMITS
        ),
        Err(JournalError::MissingActors)
    );
    let mut invalid = MARK;
    invalid[60] = 2;
    assert_eq!(
        decode_mark(&invalid, LIMITS),
        Err(JournalError::InvalidDurability(2))
    );
    let mut synced = MARK;
    synced[60] = 1;
    assert_eq!(
        decode_mark(&synced, LIMITS)?.receipts[0].durability,
        Durability::FileAndDirectorySynced
    );
    // Another valid transaction embeds different full plan bytes, not the old plan.
    let mut other = PLAN;
    other[12] = 8;
    let bytes = encode_mark(
        &JournalMark {
            plan_bytes: &other,
            receipts: vec![receipt(1)],
        },
        LIMITS,
    )?;
    assert_ne!(decode_mark(&bytes, LIMITS)?.plan_bytes, PLAN);
    assert_eq!(PLAN[12], 7);
    assert_eq!(MARK[60], 0);
    Ok(())
}
