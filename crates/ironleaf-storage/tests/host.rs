//! Filesystem and pure-envelope fixtures: source only, never execute here.
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::RootMode;
use ironleaf_storage::{
    RecordError, RecordLimits,
    host::{Durability, EnvelopeError, HostError, HostStore, decode_envelope},
    write_chunk_record,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const LIMITS: RecordLimits = RecordLimits {
    maximum_bytes: 512,
    maximum_entries: 4,
};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);
struct TestRoot {
    path: PathBuf,
}
impl TestRoot {
    fn new() -> Result<Self, String> {
        let temporary = fs::canonicalize(std::env::temp_dir()).map_err(|e| format!("{e:?}"))?;
        for _ in 0..64 {
            let serial = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
            let path = temporary.join(format!(
                "ironleaf-host-fixture-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("{error:?}")),
            }
        }
        Err("bounded fixture creation attempts exhausted".into())
    }
}
impl Drop for TestRoot {
    fn drop(&mut self) {
        // This path was exclusively created by this fixture; never a caller root.
        let _ = fs::remove_dir_all(&self.path);
    }
}
fn failure(error: HostError) -> String {
    format!("{error:?}")
}
fn sample() -> ChunkSnapshot {
    ChunkSnapshot {
        position: ChunkPos {
            x: i32::MIN,
            z: i32::MAX,
        },
        default_state: BlockState(0),
        entries: vec![(
            LocalBlockPos {
                x: 15,
                y: i32::MIN,
                z: 0,
            },
            BlockState(u32::MAX),
        )],
    }
}
fn target(root: &Path, position: ChunkPos) -> PathBuf {
    root.join(format!("chunk_{}_{}.ilcf", position.x, position.z))
}
fn envelope(snapshot: &ChunkSnapshot, generation: u64) -> Result<Vec<u8>, String> {
    let mut record = [0; 512];
    let size = write_chunk_record(snapshot, RootMode::NamedFile, LIMITS, &mut record)
        .map_err(|e| format!("{e:?}"))?;
    let mut bytes = b"ILCF\x01".to_vec();
    bytes.extend_from_slice(&generation.to_be_bytes());
    bytes.extend_from_slice(&record[..size]);
    Ok(bytes)
}

#[test]
fn pure_envelope_identity_generation_and_record_boundaries() -> Result<(), String> {
    let input = sample();
    let bytes = envelope(&input, u64::MAX)?;
    let parsed = decode_envelope(&bytes, LIMITS).map_err(failure)?;
    assert_eq!(parsed.generation, u64::MAX);
    assert_eq!(parsed.snapshot, input);
    for end in 0..bytes.len() {
        assert!(decode_envelope(&bytes[..end], LIMITS).is_err());
    }
    let mut bad_magic = bytes.clone();
    bad_magic[0] = b'X';
    assert!(matches!(
        decode_envelope(&bad_magic, LIMITS),
        Err(HostError::Envelope(EnvelopeError::InvalidMagic))
    ));
    let mut version = bytes.clone();
    version[4] = 2;
    assert!(matches!(
        decode_envelope(&version, LIMITS),
        Err(HostError::Envelope(EnvelopeError::InvalidMagic))
    ));
    let mut zero = bytes.clone();
    zero[5..13].fill(0);
    assert!(matches!(
        decode_envelope(&zero, LIMITS),
        Err(HostError::Envelope(EnvelopeError::InvalidGeneration))
    ));
    let mut trailing = bytes;
    trailing.push(0);
    assert!(matches!(
        decode_envelope(&trailing, LIMITS),
        Err(HostError::Record(_))
    ));
    assert!(matches!(
        decode_envelope(
            &[0; 13],
            RecordLimits {
                maximum_bytes: usize::MAX,
                ..LIMITS
            }
        ),
        Err(HostError::LimitsOverflow)
    ));
    assert!(matches!(
        decode_envelope(&[0; 526], LIMITS),
        Err(HostError::FileLimit)
    ));
    Ok(())
}

#[test]
fn exclusive_lock_release_and_stale_lock_fail_closed() -> Result<(), String> {
    let fixture = TestRoot::new()?;
    let store = HostStore::open(&fixture.path, LIMITS).map_err(failure)?;
    assert!(matches!(
        HostStore::open(&fixture.path, LIMITS),
        Err(HostError::AlreadyLocked)
    ));
    assert!(fixture.path.join(".ironleaf-writer.lock").is_file());
    drop(store);
    assert!(!fixture.path.join(".ironleaf-writer.lock").exists());
    let store = HostStore::open(&fixture.path, LIMITS).map_err(failure)?;
    drop(store);
    fs::write(fixture.path.join(".ironleaf-writer.lock"), b"stale")
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        HostStore::open(&fixture.path, LIMITS),
        Err(HostError::AlreadyLocked)
    ));
    assert_eq!(
        fs::read(fixture.path.join(".ironleaf-writer.lock")).map_err(|e| format!("{e:?}"))?,
        b"stale"
    );
    Ok(())
}

#[test]
fn commit_reload_and_stale_generation_preserve_valid_target() -> Result<(), String> {
    let fixture = TestRoot::new()?;
    let original = sample();
    let mut store = HostStore::open(&fixture.path, LIMITS).map_err(failure)?;
    assert_eq!(store.read(original.position).map_err(failure)?, None);
    let first = store.commit(&original, None).map_err(failure)?;
    assert_eq!(first.generation, 1);
    #[cfg(windows)]
    assert_eq!(first.durability, Durability::DirectoryUnconfirmed);
    #[cfg(not(windows))]
    assert!(matches!(
        first.durability,
        Durability::FileAndDirectorySynced | Durability::DirectoryUnconfirmed
    ));
    let before =
        fs::read(target(&fixture.path, original.position)).map_err(|e| format!("{e:?}"))?;
    let mut changed = original.clone();
    changed.entries[0].1 = BlockState(1);
    assert!(matches!(
        store.commit(&changed, None),
        Err(HostError::GenerationConflict {
            expected: None,
            actual: Some(1)
        })
    ));
    assert_eq!(
        fs::read(target(&fixture.path, original.position)).map_err(|e| format!("{e:?}"))?,
        before
    );
    assert_eq!(
        store.commit(&changed, Some(1)).map_err(failure)?.generation,
        2
    );
    assert!(matches!(
        store.commit(&original, Some(1)),
        Err(HostError::GenerationConflict {
            expected: Some(1),
            actual: Some(2)
        })
    ));
    drop(store);
    let reopened = HostStore::open(&fixture.path, LIMITS).map_err(failure)?;
    let stored = reopened
        .read(original.position)
        .map_err(failure)?
        .ok_or("record missing")?;
    assert_eq!(stored.generation, 2);
    assert_eq!(stored.snapshot, changed);
    Ok(())
}

#[test]
fn malformed_oversized_and_wrong_coordinate_files_are_never_repaired() -> Result<(), String> {
    let fixture = TestRoot::new()?;
    let mut store = HostStore::open(&fixture.path, LIMITS).map_err(failure)?;
    let snapshot = sample();
    let path = target(&fixture.path, snapshot.position);
    fs::write(&path, b"broken").map_err(|e| format!("{e:?}"))?;
    assert!(store.read(snapshot.position).is_err());
    assert!(store.commit(&snapshot, None).is_err());
    assert_eq!(fs::read(&path).map_err(|e| format!("{e:?}"))?, b"broken");
    let oversized = vec![0; 526];
    fs::write(&path, &oversized).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.read(snapshot.position),
        Err(HostError::FileLimit)
    ));
    assert!(matches!(
        store.commit(&snapshot, None),
        Err(HostError::FileLimit)
    ));
    assert_eq!(fs::read(&path).map_err(|e| format!("{e:?}"))?, oversized);
    let mut wrong = snapshot.clone();
    wrong.position.x = 0;
    let bytes = envelope(&wrong, 1)?;
    fs::write(&path, &bytes).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.read(snapshot.position),
        Err(HostError::CoordinateMismatch)
    ));
    assert!(matches!(
        store.commit(&snapshot, Some(1)),
        Err(HostError::CoordinateMismatch)
    ));
    assert_eq!(fs::read(&path).map_err(|e| format!("{e:?}"))?, bytes);
    Ok(())
}

#[test]
fn pre_rename_validation_stale_temp_and_generation_overflow_preserve_target() -> Result<(), String>
{
    let fixture = TestRoot::new()?;
    let mut store = HostStore::open(&fixture.path, LIMITS).map_err(failure)?;
    let snapshot = sample();
    store.commit(&snapshot, None).map_err(failure)?;
    let path = target(&fixture.path, snapshot.position);
    let before = fs::read(&path).map_err(|e| format!("{e:?}"))?;
    let mut invalid = snapshot.clone();
    invalid.entries[0].1 = invalid.default_state;
    assert!(matches!(
        store.commit(&invalid, Some(1)),
        Err(HostError::Record(RecordError::RedundantDefaultEntry))
    ));
    assert_eq!(fs::read(&path).map_err(|e| format!("{e:?}"))?, before);
    let temporary = fixture.path.join(format!(
        "chunk_{}_{}.ilcf.tmp",
        snapshot.position.x, snapshot.position.z
    ));
    fs::write(&temporary, b"leftover").map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.commit(&snapshot, Some(1)),
        Err(HostError::TempExists)
    ));
    assert_eq!(
        fs::read(&temporary).map_err(|e| format!("{e:?}"))?,
        b"leftover"
    );
    assert_eq!(fs::read(&path).map_err(|e| format!("{e:?}"))?, before);
    fs::remove_file(&temporary).map_err(|e| format!("{e:?}"))?; // This fixture created it.
    let maximum_generation = envelope(&snapshot, u64::MAX)?;
    fs::write(&path, &maximum_generation).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.commit(&snapshot, Some(u64::MAX)),
        Err(HostError::GenerationOverflow)
    ));
    assert_eq!(
        fs::read(&path).map_err(|e| format!("{e:?}"))?,
        maximum_generation
    );
    Ok(())
}

#[test]
fn nonregular_target_and_temp_paths_are_rejected() -> Result<(), String> {
    let fixture = TestRoot::new()?;
    let mut store = HostStore::open(&fixture.path, LIMITS).map_err(failure)?;
    let snapshot = sample();
    let path = target(&fixture.path, snapshot.position);
    fs::create_dir(&path).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.read(snapshot.position),
        Err(HostError::UnsafePath)
    ));
    assert!(matches!(
        store.commit(&snapshot, None),
        Err(HostError::UnsafePath)
    ));
    fs::remove_dir(&path).map_err(|e| format!("{e:?}"))?; // Owned empty fixture directory.
    let temporary = fixture.path.join(format!(
        "chunk_{}_{}.ilcf.tmp",
        snapshot.position.x, snapshot.position.z
    ));
    fs::create_dir(&temporary).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.commit(&snapshot, None),
        Err(HostError::UnsafePath)
    ));
    assert!(!path.exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlink_root_target_and_temporary_are_rejected_without_following() -> Result<(), String> {
    use std::os::unix::fs::symlink;
    let fixture = TestRoot::new()?;
    let trusted = fixture.path.join("trusted");
    fs::create_dir(&trusted).map_err(|e| format!("{e:?}"))?;
    let root_link = fixture.path.join("root-link");
    symlink(&trusted, &root_link).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        HostStore::open(&root_link, LIMITS),
        Err(HostError::InvalidRoot)
    ));
    let mut store = HostStore::open(&trusted, LIMITS).map_err(failure)?;
    let snapshot = sample();
    let destination = fixture.path.join("untouched");
    fs::write(&destination, b"keep").map_err(|e| format!("{e:?}"))?;
    let path = target(&trusted, snapshot.position);
    symlink(&destination, &path).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.read(snapshot.position),
        Err(HostError::UnsafePath)
    ));
    assert!(matches!(
        store.commit(&snapshot, None),
        Err(HostError::UnsafePath)
    ));
    fs::remove_file(&path).map_err(|e| format!("{e:?}"))?;
    let temporary = trusted.join(format!(
        "chunk_{}_{}.ilcf.tmp",
        snapshot.position.x, snapshot.position.z
    ));
    symlink(&destination, &temporary).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        store.commit(&snapshot, None),
        Err(HostError::UnsafePath)
    ));
    assert_eq!(
        fs::read(&destination).map_err(|e| format!("{e:?}"))?,
        b"keep"
    );
    Ok(())
}
