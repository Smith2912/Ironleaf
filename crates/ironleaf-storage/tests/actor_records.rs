//! Independently authored codec/host fixture source. Never execute these bodies here.
use ironleaf_model::BlockPos;
use ironleaf_storage::{
    RecordLimits,
    actors::{
        ActorRecord, ActorRecordError, ActorRecordLimits, StoredActor, StoredStack,
        decode_actor_record, encode_actor_record, validate_actor_record,
    },
    host::{EnvelopeError, HostActorError, HostError, HostStore, decode_actor_envelope},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const LIMITS: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 512,
    maximum_actors: 2,
    maximum_slots_per_actor: 2,
    maximum_total_slots: 4,
};
const HOST: RecordLimits = RecordLimits {
    maximum_bytes: 512,
    maximum_entries: 4,
};
// Header9 + actor32 + empty1 + occupied9, independent literal field offsets.
const LITERAL: [u8; 51] = [
    b'I', b'L', b'A', b'R', 1, 0, 0, 0, 1, 0, 0, 0, 7, 255, 255, 255, 255, 255, 255, 255, 255, 128,
    0, 0, 0, 0, 0, 0, 0, 127, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 2, 0, 1, 255, 255, 255,
    255, 255, 255, 255, 255,
];
fn record() -> ActorRecord {
    ActorRecord {
        entries: vec![StoredActor {
            slot: 7,
            revision: u64::MAX,
            position: BlockPos {
                x: i32::MIN,
                y: 0,
                z: i32::MAX,
            },
            maximum_stack_count: u32::MAX,
            inventory: vec![
                None,
                Some(StoredStack {
                    item: u32::MAX,
                    count: u32::MAX,
                    wear: None,
                }),
            ],
        }],
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
struct FixtureRoot {
    path: PathBuf,
    parent: PathBuf,
}
impl FixtureRoot {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..64 {
            #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
            let serial = NEXT_ROOT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(show)?;
            let path = parent.join(format!(
                "ironleaf-actor-record-m21-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned fixture acquisition bound exhausted".into())
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        // Exclusively created direct child of canonical temp root; never caller input.
        if self.path.parent() == Some(self.parent.as_path()) && self.path != self.parent {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
fn envelope(generation: u64) -> Vec<u8> {
    let mut output = b"ILAF\x01".to_vec();
    output.extend_from_slice(&generation.to_be_bytes());
    output.extend_from_slice(&LITERAL);
    output
}

#[test]
fn literal_roundtrip_extremes_empty_and_all_truncations_are_exact() -> Result<(), ActorRecordError>
{
    assert_eq!(validate_actor_record(&record(), LIMITS)?, 51);
    assert_eq!(encode_actor_record(&record(), LIMITS)?, LITERAL);
    assert_eq!(decode_actor_record(&LITERAL, LIMITS)?, record());
    for end in 0..LITERAL.len() {
        assert!(matches!(
            decode_actor_record(&LITERAL[..end], LIMITS),
            Err(ActorRecordError::Wire(_))
        ));
    }
    let empty = ActorRecord {
        entries: Vec::new(),
    };
    assert_eq!(encode_actor_record(&empty, LIMITS)?, b"ILAR\x01\0\0\0\0");
    assert_eq!(decode_actor_record(b"ILAR\x01\0\0\0\0", LIMITS)?, empty);
    Ok(())
}

#[test]
fn independent_caps_noncanonical_records_and_hostile_fields_are_rejected()
-> Result<(), ActorRecordError> {
    let exact = ActorRecordLimits {
        maximum_bytes: 51,
        maximum_actors: 1,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 2,
    };
    assert_eq!(decode_actor_record(&LITERAL, exact)?, record());
    for (limits, error) in [
        (
            ActorRecordLimits {
                maximum_bytes: 50,
                ..exact
            },
            ActorRecordError::ByteLimit,
        ),
        (
            ActorRecordLimits {
                maximum_actors: 0,
                ..exact
            },
            ActorRecordError::ActorLimit,
        ),
        (
            ActorRecordLimits {
                maximum_slots_per_actor: 1,
                ..exact
            },
            ActorRecordError::SlotLimit,
        ),
        (
            ActorRecordLimits {
                maximum_total_slots: 1,
                ..exact
            },
            ActorRecordError::TotalSlotLimit,
        ),
    ] {
        assert_eq!(decode_actor_record(&LITERAL, limits), Err(error));
        assert_eq!(encode_actor_record(&record(), limits), Err(error));
    }
    for (offset, value, error) in [
        (0, b'X', ActorRecordError::InvalidMagic),
        (4, 3, ActorRecordError::UnsupportedVersion(3)),
        (42, 2, ActorRecordError::InvalidPresence(2)),
    ] {
        let mut input = LITERAL;
        input[offset] = value;
        assert_eq!(decode_actor_record(&input, LIMITS), Err(error));
    }
    let mut zero_max = LITERAL;
    zero_max[33..37].fill(0);
    assert_eq!(
        decode_actor_record(&zero_max, LIMITS),
        Err(ActorRecordError::InvalidMaximumCount)
    );
    let mut zero_count = LITERAL;
    zero_count[47..51].fill(0);
    assert_eq!(
        decode_actor_record(&zero_count, LIMITS),
        Err(ActorRecordError::InvalidCount)
    );
    let mut above_max = LITERAL;
    above_max[33..37].copy_from_slice(&1_u32.to_be_bytes());
    assert_eq!(
        decode_actor_record(&above_max, LIMITS),
        Err(ActorRecordError::InvalidCount)
    );
    let mut trailing = LITERAL.to_vec();
    trailing.push(0);
    assert_eq!(
        decode_actor_record(&trailing, LIMITS),
        Err(ActorRecordError::TrailingData)
    );
    let mut duplicate = record();
    duplicate.entries.push(duplicate.entries[0].clone());
    assert_eq!(
        encode_actor_record(&duplicate, LIMITS),
        Err(ActorRecordError::DuplicateSlot)
    );
    duplicate.entries[1].slot = 6;
    assert_eq!(
        encode_actor_record(&duplicate, LIMITS),
        Err(ActorRecordError::NonCanonicalOrder)
    );
    let mut huge_slots = LITERAL;
    huge_slots[37..41].fill(255);
    assert_eq!(
        decode_actor_record(&huge_slots, LIMITS),
        Err(ActorRecordError::SlotLimit)
    );
    Ok(())
}

#[test]
fn host_actor_generations_corruption_and_existing_temp_preserve_record_bytes() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(&root.path, HOST).map_err(show)?;
    assert!(store.read_actors(LIMITS).map_err(show)?.is_none());
    let first = store.commit_actors(&record(), None, LIMITS).map_err(show)?;
    assert_eq!(first.generation, 1);
    let stored = store
        .read_actors(LIMITS)
        .map_err(show)?
        .ok_or("missing committed actors")?;
    assert_eq!(stored.record, record());
    assert_eq!(stored.generation, 1);
    let target = root.path.join("actors.ilaf");
    let temporary = root.path.join("actors.ilaf.tmp");
    let before = fs::read(&target).map_err(show)?;
    assert!(matches!(
        store.commit_actors(&record(), None, LIMITS),
        Err(HostActorError::Host(HostError::GenerationConflict {
            expected: None,
            actual: Some(1)
        }))
    ));
    assert_eq!(fs::read(&target).map_err(show)?, before);
    fs::write(&temporary, b"owned fixture leftover").map_err(show)?;
    assert!(matches!(
        store.commit_actors(&record(), Some(1), LIMITS),
        Err(HostActorError::Host(HostError::TempExists))
    ));
    assert_eq!(
        fs::read(&temporary).map_err(show)?,
        b"owned fixture leftover"
    );
    assert_eq!(fs::read(&target).map_err(show)?, before);
    fs::write(&target, b"authored corrupt actor bytes").map_err(show)?;
    assert!(store.read_actors(LIMITS).is_err());
    assert!(store.commit_actors(&record(), Some(1), LIMITS).is_err());
    assert_eq!(
        fs::read(&target).map_err(show)?,
        b"authored corrupt actor bytes"
    );
    assert_eq!(
        fs::read(&temporary).map_err(show)?,
        b"owned fixture leftover"
    );
    Ok(())
}

#[test]
fn actor_envelope_generation_and_tighter_host_cap_fail_before_creation() -> Result<(), String> {
    assert_eq!(
        decode_actor_envelope(&envelope(1), LIMITS)
            .map_err(show)?
            .record,
        record()
    );
    assert!(matches!(
        decode_actor_envelope(&envelope(0), LIMITS),
        Err(HostActorError::Host(HostError::Envelope(
            EnvelopeError::InvalidGeneration
        )))
    ));
    for end in 0..13 {
        assert!(matches!(
            decode_actor_envelope(&envelope(1)[..end], LIMITS),
            Err(HostActorError::Host(HostError::Envelope(
                EnvelopeError::Truncated
            )))
        ));
    }
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(
        &root.path,
        RecordLimits {
            maximum_bytes: 40,
            ..HOST
        },
    )
    .map_err(show)?;
    assert!(matches!(
        store.commit_actors(&record(), None, LIMITS),
        Err(HostActorError::Codec(ActorRecordError::ByteLimit))
    ));
    assert!(!root.path.join("actors.ilaf").exists());
    assert!(!root.path.join("actors.ilaf.tmp").exists());
    drop(store);
    let mut store = HostStore::open(&root.path, HOST).map_err(show)?;
    fs::write(root.path.join("actors.ilaf"), envelope(u64::MAX)).map_err(show)?;
    assert!(matches!(
        store.commit_actors(&record(), Some(u64::MAX), LIMITS),
        Err(HostActorError::Host(HostError::GenerationOverflow))
    ));
    assert_eq!(
        fs::read(root.path.join("actors.ilaf")).map_err(show)?,
        envelope(u64::MAX)
    );
    assert!(!root.path.join("actors.ilaf.tmp").exists());
    Ok(())
}
