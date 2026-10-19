//! Original byte vectors; no game, native session or filesystem execution.
use ironleaf_model::BlockPos;
use ironleaf_storage::actors::{
    ActorRecord, ActorRecordError, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear,
    decode_actor_record, encode_actor_record, validate_encoded_actor_record,
};
const LIMITS: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 256,
    maximum_actors: 1,
    maximum_slots_per_actor: 4,
    maximum_total_slots: 4,
};
fn record(wear: Option<StoredToolWear>) -> ActorRecord {
    ActorRecord {
        entries: vec![StoredActor {
            slot: 0,
            revision: 3,
            position: BlockPos { x: 1, y: 2, z: 3 },
            maximum_stack_count: 64,
            inventory: vec![Some(StoredStack {
                item: 24,
                count: 1,
                wear,
            })],
        }],
    }
}
fn literal() -> Vec<u8> {
    // Header9, actor32, occupied9, wear-tag1, two unsigned fields8.
    vec![
        b'I', b'L', b'A', b'R', 2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 1, 0,
        0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 64, 0, 0, 0, 1, 1, 0, 0, 0, 24, 0, 0, 0, 1, 1, 0, 0, 0, 7, 0,
        0, 0, 10,
    ]
}
#[test]
fn literal_v2_and_every_truncation_preserve_exact_wear() -> Result<(), ActorRecordError> {
    let bytes = literal();
    let source = record(Some(StoredToolWear {
        damage: 7,
        maximum: 10,
    }));
    assert_eq!(bytes.len(), 59);
    assert_eq!(encode_actor_record(&source, LIMITS)?, bytes);
    assert_eq!(decode_actor_record(&bytes, LIMITS)?, source);
    for end in 0..bytes.len() {
        assert!(
            validate_encoded_actor_record(&bytes[..end], LIMITS).is_err(),
            "end {end}"
        );
        assert!(
            decode_actor_record(&bytes[..end], LIMITS).is_err(),
            "end {end}"
        );
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert_eq!(
        validate_encoded_actor_record(&trailing, LIMITS),
        Err(ActorRecordError::TrailingData)
    );
    Ok(())
}
#[test]
fn plain_records_keep_v1_exactly_and_v2_requires_actual_tool_metadata()
-> Result<(), ActorRecordError> {
    let mut legacy = literal()[..50].to_vec();
    legacy[4] = 1;
    let source = record(None);
    assert_eq!(encode_actor_record(&source, LIMITS)?, legacy);
    assert_eq!(decode_actor_record(&legacy, LIMITS)?, source);
    let mut noncanonical = legacy;
    noncanonical[4] = 2;
    noncanonical.push(0);
    assert_eq!(
        validate_encoded_actor_record(&noncanonical, LIMITS),
        Err(ActorRecordError::NonCanonicalToolVersion)
    );
    Ok(())
}
#[test]
fn malformed_wear_counts_presence_and_limits_refuse_before_decode() {
    for (offset, replacement, expected) in [
        (50, 2, ActorRecordError::InvalidWearPresence(2)),
        (49, 2, ActorRecordError::InvalidToolCount),
        (54, 10, ActorRecordError::InvalidToolWear),
        (58, 0, ActorRecordError::InvalidToolWear),
    ] {
        let mut bytes = literal();
        bytes[offset] = replacement;
        assert_eq!(validate_encoded_actor_record(&bytes, LIMITS), Err(expected));
        assert_eq!(decode_actor_record(&bytes, LIMITS), Err(expected));
    }
    let mut limits = LIMITS;
    limits.maximum_bytes = 58;
    assert_eq!(
        validate_encoded_actor_record(&literal(), limits),
        Err(ActorRecordError::ByteLimit)
    );
    let invalid = record(Some(StoredToolWear {
        damage: 1,
        maximum: 1,
    }));
    assert_eq!(
        encode_actor_record(&invalid, LIMITS),
        Err(ActorRecordError::InvalidToolWear)
    );
}

#[test]
fn shape_limits_precede_wear_scan_and_keep_owned_records_unchanged() {
    use ironleaf_storage::actors::validate_actor_record;
    let mut source = record(Some(StoredToolWear {
        damage: 1,
        maximum: 1,
    }));
    let before = source.clone();
    let tight = ActorRecordLimits {
        maximum_slots_per_actor: 0,
        ..LIMITS
    };
    assert_eq!(
        validate_actor_record(&source, tight),
        Err(ActorRecordError::SlotLimit)
    );
    assert_eq!(source, before);
    let tight = ActorRecordLimits {
        maximum_total_slots: 0,
        ..LIMITS
    };
    assert_eq!(
        validate_actor_record(&source, tight),
        Err(ActorRecordError::TotalSlotLimit)
    );
    source.entries[0].inventory[0] = None;
    assert_eq!(
        validate_actor_record(
            &source,
            ActorRecordLimits {
                maximum_slots_per_actor: 0,
                ..LIMITS
            }
        ),
        Err(ActorRecordError::SlotLimit)
    );
}
