use ironleaf_model::{BlockPos, BlockState, ChunkPos};
#[cfg(unix)]
use ironleaf_storage::host::Durability;
use ironleaf_storage::{
    RecordLimits,
    actors::{ActorRecord, ActorRecordLimits, StoredActor},
    host::{HostError, HostStore, survival::*},
    playable::{IdentityEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    survival_record::*,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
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

static SERIAL: AtomicU64 = AtomicU64::new(1);
struct Root(PathBuf);
impl Root {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            let n = SERIAL.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(
                "ironleaf-survival-store-{}-{n}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(show(e)),
            }
        }
        Err("bounded fixture allocation".into())
    }
    fn store(&self) -> Result<HostStore, String> {
        HostStore::open(
            &self.0,
            RecordLimits {
                maximum_bytes: 65536,
                maximum_entries: 1024,
            },
        )
        .map_err(show)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn binding() -> SurvivalStoreBinding {
    SurvivalStoreBinding {
        world_id: [5; 16],
        identity_key: [9; 16],
        chunk: ChunkPos { x: -1, z: 2 },
        profile: SurvivalProfile {
            binding: [1; 16],
            items: [101, 102, 103, 104, 105, 106, 107],
            states: [0, 11, 12, 13, 14, 15].map(BlockState),
            tool_durability: [11, 19],
            stack_limit: 64,
            protected: vec![BlockState(16)],
        },
        source: MaterialUnits { wood: 8, stone: 1 },
        protected_positions: vec![(LocalBlockPos { x: 2, y: 0, z: 0 }, BlockState(16))],
    }
}

#[test]
fn actual_envelope_generation_lock_and_reopen() -> Result<(), String> {
    let root = Root::new()?;
    let mut store = root.store()?;
    let record = fixture();
    let before = record.clone();
    let b = binding();
    let l = limits();
    assert!(root.store().is_err());
    assert_eq!(store.probe_survival(&b, l).map_err(show)?, None);
    assert!(matches!(
        store.load_survival(&b, 0, l),
        Err(SurvivalHostError::InvalidGeneration)
    ));
    assert!(matches!(
        store.load_survival(&b, 1, l),
        Err(SurvivalHostError::Missing)
    ));
    assert!(matches!(
        store.commit_survival(&record, &b, Some(1), l),
        Err(SurvivalHostError::Host(HostError::GenerationConflict {
            expected: Some(1),
            actual: None
        }))
    ));
    let receipt = store.commit_survival(&record, &b, None, l).map_err(show)?;
    assert_eq!(receipt.generation(), 1);
    assert_eq!(receipt.world_id(), [5; 16]);
    let bytes = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
    assert_eq!(&bytes[..13], b"ILSF\x01\0\0\0\0\0\0\0\x01");
    assert_eq!(&bytes[13..18], b"ILSR\x01");
    assert_eq!(
        &bytes[13..],
        encode_survival_record(&record, l).map_err(show)?.as_slice()
    );
    assert!(!root.0.join("playable.ilpf").exists());
    drop(store);
    let mut store = root.store()?;
    let visible = store
        .probe_survival(&b, l)
        .map_err(show)?
        .ok_or("missing")?;
    assert_eq!(visible.generation(), 1);
    assert_eq!(visible.world_id(), [5; 16]);
    let loaded = store.load_survival(&b, 1, l);
    #[cfg(unix)]
    {
        let loaded = loaded.map_err(show)?;
        assert_eq!(loaded.record(), &record);
        assert_eq!(
            loaded.receipt().durability(),
            Durability::FileAndDirectorySynced
        );
        let (back, receipt) = loaded.into_parts();
        assert_eq!(back, record);
        assert_eq!(receipt.generation(), 1);
    }
    #[cfg(windows)]
    assert!(matches!(
        loaded,
        Err(SurvivalHostError::DirectoryUnconfirmed)
    ));
    assert!(matches!(
        store.commit_survival(&record, &b, None, l),
        Err(SurvivalHostError::Host(HostError::GenerationConflict {
            expected: None,
            actual: Some(1)
        }))
    ));
    assert!(matches!(
        store.load_survival(&b, 2, l),
        Err(SurvivalHostError::Host(HostError::GenerationConflict {
            expected: Some(2),
            actual: Some(1)
        }))
    ));
    assert_eq!(
        store
            .commit_survival(&record, &b, Some(1), l)
            .map_err(show)?
            .generation(),
        2
    );
    assert_eq!(record, before);
    Ok(())
}
#[test]
fn trusted_binding_checks_existing_and_candidate_without_writes() -> Result<(), String> {
    let root = Root::new()?;
    let mut store = root.store()?;
    let record = fixture();
    let b = binding();
    let l = limits();
    store.commit_survival(&record, &b, None, l).map_err(show)?;
    let bytes = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
    for mutation in 0..10 {
        let mut wrong = b.clone();
        match mutation {
            0 => wrong.world_id = [6; 16],
            1 => wrong.identity_key = [8; 16],
            2 => wrong.chunk.x = 0,
            3 => wrong.profile.binding = [2; 16],
            4 => wrong.profile.items[0] = 108,
            5 => wrong.profile.tool_durability[0] = 12,
            6 => wrong.source.wood = 9,
            7 => wrong.protected_positions.clear(),
            8 => wrong.protected_positions[0].0.x = 3,
            _ => wrong
                .protected_positions
                .push((LocalBlockPos { x: 3, y: 0, z: 0 }, BlockState(16))),
        }
        assert!(store.probe_survival(&wrong, l).is_err());
        assert!(store.load_survival(&wrong, 1, l).is_err());
        assert!(store.commit_survival(&record, &wrong, Some(1), l).is_err());
        assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, bytes);
        assert!(!root.0.join("survival.ilpf.tmp").exists());
    }
    for mutation in 0..4 {
        let mut candidate = record.clone();
        match mutation {
            0 => candidate.playable.identities[0].key = [7; 16],
            1 => candidate
                .playable
                .world
                .entries
                .pop()
                .map(|_| ())
                .unwrap_or(()),
            2 => candidate.playable.world.entries[2].0.x = 3,
            _ => candidate.ledger.source.wood = 9,
        };
        let before = candidate.clone();
        assert!(store.commit_survival(&candidate, &b, Some(1), l).is_err());
        assert_eq!(candidate, before);
        assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, bytes);
    }
    Ok(())
}
#[test]
fn invalid_external_policy_refuses_even_absent_namespace() -> Result<(), String> {
    let root = Root::new()?;
    let store = root.store()?;
    let l = limits();
    for mutation in 0..8 {
        let mut b = binding();
        match mutation {
            0 => b.profile.binding = [0; 16],
            1 => b.profile.items[1] = 101,
            2 => b.profile.states[1] = BlockState(0),
            3 => b.profile.tool_durability[0] = 0,
            4 => b.profile.protected.push(BlockState(16)),
            5 => b.protected_positions.push(b.protected_positions[0]),
            6 => b.protected_positions[0].0.x = 16,
            _ => b.protected_positions[0].1 = BlockState(11),
        };
        assert!(matches!(
            store.probe_survival(&b, l),
            Err(SurvivalHostError::InvalidBinding)
        ));
    }
    assert!(!root.0.join("survival.ilpf").exists());
    Ok(())
}
#[test]
fn corrupt_oversize_unsafe_and_leftover_files_never_fallback() -> Result<(), String> {
    let root = Root::new()?;
    let mut store = root.store()?;
    let r = fixture();
    let b = binding();
    let l = limits();
    // A separate legacy target/temp is deliberately opaque and never inspected.
    fs::write(root.0.join("playable.ilpf"), b"protected legacy data").map_err(show)?;
    fs::write(
        root.0.join("playable.ilpf.tmp"),
        b"protected legacy partial",
    )
    .map_err(show)?;
    store.commit_survival(&r, &b, None, l).map_err(show)?;
    let good = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
    let mut zero = good.clone();
    zero[5..13].fill(0);
    let mut wrong_magic = good.clone();
    wrong_magic[..5].copy_from_slice(b"ILPF\x01");
    let mut overflow = good.clone();
    overflow[5..13].copy_from_slice(&u64::MAX.to_be_bytes());
    let mut malformed = good.clone();
    malformed[13] = 0;
    for bytes in [
        b"ILSF\x01".to_vec(),
        zero,
        wrong_magic,
        malformed,
        vec![0; l.maximum_bytes + 14],
    ] {
        fs::write(root.0.join("survival.ilpf"), &bytes).map_err(show)?;
        assert!(store.probe_survival(&b, l).is_err());
        assert!(store.commit_survival(&r, &b, None, l).is_err());
        assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, bytes);
    }
    fs::write(root.0.join("survival.ilpf"), &overflow).map_err(show)?;
    assert!(matches!(
        store.commit_survival(&r, &b, Some(u64::MAX), l),
        Err(SurvivalHostError::Host(HostError::GenerationOverflow))
    ));
    fs::write(root.0.join("survival.ilpf"), &good).map_err(show)?;
    fs::write(root.0.join("survival.ilpf.tmp"), b"partial evidence").map_err(show)?;
    assert!(matches!(
        store.probe_survival(&b, l),
        Err(SurvivalHostError::Host(HostError::TempExists))
    ));
    assert!(store.commit_survival(&r, &b, Some(1), l).is_err());
    assert_eq!(
        fs::read(root.0.join("survival.ilpf.tmp")).map_err(show)?,
        b"partial evidence"
    );
    assert_eq!(fs::read(root.0.join("survival.ilpf")).map_err(show)?, good);
    fs::remove_file(root.0.join("survival.ilpf.tmp")).map_err(show)?;
    fs::remove_file(root.0.join("survival.ilpf")).map_err(show)?;
    fs::create_dir(root.0.join("survival.ilpf")).map_err(show)?;
    assert!(matches!(
        store.probe_survival(&b, l),
        Err(SurvivalHostError::Host(HostError::UnsafePath))
    ));
    assert_eq!(
        fs::read(root.0.join("playable.ilpf")).map_err(show)?,
        b"protected legacy data"
    );
    assert_eq!(
        fs::read(root.0.join("playable.ilpf.tmp")).map_err(show)?,
        b"protected legacy partial"
    );
    Ok(())
}
#[cfg(unix)]
#[test]
fn survival_hardlink_and_symlink_refused_without_changing_legacy_contract() -> Result<(), String> {
    use std::os::unix::fs::symlink;
    let root = Root::new()?;
    let mut store = root.store()?;
    let r = fixture();
    let b = binding();
    let l = limits();
    store
        .commit_playable(&r.playable, None, l.playable)
        .map_err(show)?;
    fs::hard_link(root.0.join("playable.ilpf"), root.0.join("legacy-link")).map_err(show)?;
    assert_eq!(
        store
            .probe_playable(l.playable)
            .map_err(show)?
            .ok_or("missing legacy")?
            .generation(),
        1
    );
    store.commit_survival(&r, &b, None, l).map_err(show)?;
    let bytes = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
    fs::hard_link(root.0.join("survival.ilpf"), root.0.join("retained-link")).map_err(show)?;
    assert!(matches!(
        store.probe_survival(&b, l),
        Err(SurvivalHostError::Host(HostError::UnsafePath))
    ));
    assert!(store.commit_survival(&r, &b, Some(1), l).is_err());
    assert_eq!(fs::read(root.0.join("retained-link")).map_err(show)?, bytes);
    fs::remove_file(root.0.join("survival.ilpf")).map_err(show)?;
    symlink(root.0.join("retained-link"), root.0.join("survival.ilpf")).map_err(show)?;
    assert!(matches!(
        store.probe_survival(&b, l),
        Err(SurvivalHostError::Host(HostError::UnsafePath))
    ));
    fs::remove_file(root.0.join("survival.ilpf")).map_err(show)?;
    symlink(
        root.0.join("retained-link"),
        root.0.join("survival.ilpf.tmp"),
    )
    .map_err(show)?;
    assert!(matches!(
        store.commit_survival(&r, &b, None, l),
        Err(SurvivalHostError::Host(HostError::UnsafePath))
    ));
    assert_eq!(fs::read(root.0.join("retained-link")).map_err(show)?, bytes);
    Ok(())
}

#[test]
fn legacy_bytes_and_error_precedence_survive_shared_io_extraction() -> Result<(), String> {
    use ironleaf_storage::host::playable::PlayableHostError;
    use ironleaf_storage::playable::encode_playable_record;
    let root = Root::new()?;
    let mut store = root.store()?;
    let record = fixture().playable;
    let l = limits().playable;
    store.commit_playable(&record, None, l).map_err(show)?;
    let bytes = fs::read(root.0.join("playable.ilpf")).map_err(show)?;
    assert_eq!(&bytes[..13], b"ILPF\x01\0\0\0\0\0\0\0\x01");
    assert_eq!(
        &bytes[13..],
        encode_playable_record(&record, l).map_err(show)?.as_slice()
    );
    let mut invalid = record.clone();
    invalid.world_id = [6; 16];
    invalid.actors.entries[0].maximum_stack_count = 0;
    assert!(matches!(
        store.commit_playable(&invalid, None, l),
        Err(PlayableHostError::Host(HostError::GenerationConflict {
            expected: None,
            actual: Some(1)
        }))
    ));
    assert!(matches!(
        store.commit_playable(&invalid, Some(1), l),
        Err(PlayableHostError::WorldMismatch)
    ));
    invalid.world_id = [5; 16];
    assert!(matches!(
        store.commit_playable(&invalid, Some(1), l),
        Err(PlayableHostError::Codec(_))
    ));
    let mut overflow = bytes.clone();
    overflow[5..13].copy_from_slice(&u64::MAX.to_be_bytes());
    fs::write(root.0.join("playable.ilpf"), &overflow).map_err(show)?;
    assert!(matches!(
        store.commit_playable(&invalid, Some(u64::MAX), l),
        Err(PlayableHostError::Host(HostError::GenerationOverflow))
    ));
    fs::write(root.0.join("playable.ilpf"), b"bad source").map_err(show)?;
    assert!(matches!(
        store.commit_playable(&invalid, None, l),
        Err(PlayableHostError::Host(HostError::Envelope(_)))
    ));
    assert_eq!(
        fs::read(root.0.join("playable.ilpf")).map_err(show)?,
        b"bad source"
    );
    assert!(!root.0.join("playable.ilpf.tmp").exists());
    Ok(())
}

#[test]
fn complete_player_cursor_table_drop_wear_and_motion_reopen_exactly() -> Result<(), String> {
    use ironleaf_storage::{
        actors::{StoredStack, StoredToolWear},
        playable::MotionEntry,
        resources::StoredGroundItem,
    };
    let root = Root::new()?;
    let mut store = root.store()?;
    let mut r = fixture();
    let l = limits();
    let stack = |item, count| StoredStack {
        item,
        count,
        wear: None,
    };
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
    r.playable.motions.push(MotionEntry {
        slot: 0,
        revision: 7,
        position_bits: [-15.75_f64, 1.5, 32.25].map(f64::to_bits),
        vertical_velocity_bits: (-0.25_f64).to_bits(),
        flags: 8,
        jump_delay: 7,
    });
    let mut b = binding();
    b.source = MaterialUnits { wood: 52, stone: 4 };
    let before = r.clone();
    store.commit_survival(&r, &b, None, l).map_err(show)?;
    drop(store);
    let store = root.store()?;
    let bytes = fs::read(root.0.join("survival.ilpf")).map_err(show)?;
    let actual = decode_survival_record(&bytes[13..], l).map_err(show)?;
    assert_eq!(actual, before);
    assert_eq!(r, before);
    assert_eq!(actual.table[8], Some(stack(103, 4)));
    assert_eq!(actual.ground.entries[0].available_at, 12);
    assert_eq!(actual.ground.next_id, 4);
    assert_eq!(actual.ledger.tools[0].spent_wear, 3);
    assert_eq!(actual.ledger.tools[1].spent_wear, 4);
    #[cfg(unix)]
    assert_eq!(
        store.load_survival(&b, 1, l).map_err(show)?.record(),
        &before
    );
    #[cfg(windows)]
    assert!(matches!(
        store.load_survival(&b, 1, l),
        Err(SurvivalHostError::DirectoryUnconfirmed)
    ));
    Ok(())
}
