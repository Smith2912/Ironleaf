//! Prospective original observation scenarios; never execute these fixtures here.
use ironleaf_model::ChunkPos;
use ironleaf_storage::{
    RecordLimits,
    host::{HostStore, observation::*},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const HOST: RecordLimits = RecordLimits {
    maximum_bytes: 128,
    maximum_entries: 0,
};
const LIMITS: ObservationLimits = ObservationLimits {
    maximum_file_bytes: 32,
    maximum_operations: 4,
    maximum_read_bytes: 132,
    maximum_read_calls: 32,
};
const ACTORS: &[u8] = b"ILAF\x01\0\0\0\0\0\0\0\x01ILAR\x01\0\0\0\0";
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
        for _ in 0..32 {
            #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
            let serial = NEXT_ROOT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(show)?;
            let path = parent.join(format!(
                "ironleaf-observation-m26-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned fixture directory acquisition exhausted".into())
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        // Only the exclusively created direct child of the verified temp root.
        if self.path.parent() == Some(self.parent.as_path()) && self.path != self.parent {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[test]
fn independent_limits_and_invalid_artifacts_reject_before_observation() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(&root.path, HOST).map_err(show)?;
    for limits in [
        ObservationLimits {
            maximum_operations: 11,
            ..LIMITS
        },
        ObservationLimits {
            maximum_read_calls: 1025,
            ..LIMITS
        },
    ] {
        assert!(matches!(
            ObservationSession::new(&mut store, limits),
            Err(ObservationError::InvalidLimits)
        ));
    }
    assert!(matches!(
        ObservationSession::new(
            &mut store,
            ObservationLimits {
                maximum_file_bytes: usize::MAX,
                ..LIMITS
            }
        ),
        Err(ObservationError::LimitsOverflow)
    ));
    for (limits, error) in [
        (
            ObservationLimits {
                maximum_operations: 0,
                ..LIMITS
            },
            ObservationError::OperationLimit,
        ),
        (
            ObservationLimits {
                maximum_read_bytes: 32,
                ..LIMITS
            },
            ObservationError::ReadByteLimit,
        ),
        (
            ObservationLimits {
                maximum_read_calls: 0,
                ..LIMITS
            },
            ObservationError::ReadCallLimit,
        ),
    ] {
        let mut observer = ObservationSession::new(&mut store, limits).map_err(show)?;
        let before = observer.remaining();
        assert!(matches!(observer.capture(Artifact::Actors), Err(actual) if actual == error));
        assert_eq!(observer.remaining(), before);
    }
    let mut observer = ObservationSession::new(&mut store, LIMITS).map_err(show)?;
    let before = observer.remaining();
    assert!(matches!(
        observer.capture(Artifact::Plan(0)),
        Err(ObservationError::InvalidTransaction)
    ));
    assert!(matches!(
        observer.capture(Artifact::Mark(0)),
        Err(ObservationError::InvalidTransaction)
    ));
    assert_eq!(observer.remaining(), before);
    assert_eq!(
        observer.durability_capability(),
        DurabilityCapability::Unsupported
    );
    Ok(())
}

#[test]
fn absence_and_complete_bytes_recheck_exact_content_with_private_session_identity()
-> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(&root.path, HOST).map_err(show)?;
    let (appeared, changed) = {
        let mut observer = ObservationSession::new(&mut store, LIMITS).map_err(show)?;
        let absent = observer.capture(Artifact::Actors).map_err(show)?;
        assert!(matches!(absent.state(), CapturedState::Absent));
        assert_eq!(absent.read_calls(), 0);
        assert_eq!(
            observer.remaining(),
            ObservationCredits {
                operations: 3,
                read_bytes: 99,
                read_calls: 32
            }
        );
        fs::write(root.path.join("actors.ilaf"), ACTORS).map_err(show)?;
        let appeared = observer.recheck(&absent).map_err(show)?;
        assert_eq!(appeared.status, RecheckStatus::Changed);
        assert!(matches!(appeared.current.state(), CapturedState::Bytes(bytes) if bytes == ACTORS));
        let unchanged = observer.recheck(&appeared.current).map_err(show)?;
        assert_eq!(unchanged.status, RecheckStatus::Unchanged);
        let mut changed = ACTORS.to_vec();
        changed[21] = 1; // Raw capture does not validate nested data.
        fs::write(root.path.join("actors.ilaf"), &changed).map_err(show)?;
        let different = observer.recheck(&appeared.current).map_err(show)?;
        assert_eq!(different.status, RecheckStatus::Changed);
        assert!(
            matches!(different.current.state(), CapturedState::Bytes(bytes) if bytes == changed)
        );
        (appeared, changed)
    };
    let mut another = ObservationSession::new(&mut store, LIMITS).map_err(show)?;
    let before = another.remaining();
    assert!(matches!(
        another.recheck(&appeared.current),
        Err(ObservationError::ForeignCapture)
    ));
    assert_eq!(another.remaining(), before);
    assert_eq!(
        fs::read(root.path.join("actors.ilaf")).map_err(show)?,
        changed
    );
    Ok(())
}

#[test]
fn incomplete_capture_retains_prefix_and_cannot_be_a_recheck_baseline() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(&root.path, HOST).map_err(show)?;
    fs::write(root.path.join("actors.ilaf"), ACTORS).map_err(show)?;
    let mut observer = ObservationSession::new(
        &mut store,
        ObservationLimits {
            maximum_read_calls: 1,
            ..LIMITS
        },
    )
    .map_err(show)?;
    let capture = observer.capture(Artifact::Actors).map_err(show)?;
    assert_eq!(capture.read_calls(), 1);
    assert!(
        matches!(capture.state(), CapturedState::Failed {failure:ObservationFailure::ReadCallLimit,prefix} if ACTORS.starts_with(prefix))
    );
    let before = observer.remaining();
    assert!(matches!(
        observer.recheck(&capture),
        Err(ObservationError::IncompleteCapture)
    ));
    assert_eq!(observer.remaining(), before);
    assert!(matches!(
        observer.capture(Artifact::Actors),
        Err(ObservationError::ReadCallLimit)
    ));
    assert_eq!(observer.remaining(), before);
    assert_eq!(
        fs::read(root.path.join("actors.ilaf")).map_err(show)?,
        ACTORS
    );
    Ok(())
}

#[test]
fn metadata_size_and_nonregular_paths_are_failed_evidence_without_repair() -> Result<(), String> {
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(&root.path, HOST).map_err(show)?;
    let oversized = [9u8; 33];
    fs::write(root.path.join("actors.ilaf"), oversized).map_err(show)?;
    let mut observer = ObservationSession::new(&mut store, LIMITS).map_err(show)?;
    let capture = observer.capture(Artifact::Actors).map_err(show)?;
    assert!(
        matches!(capture.state(), CapturedState::Failed {failure:ObservationFailure::FileLimit,prefix} if prefix.is_empty())
    );
    assert_eq!(capture.read_calls(), 0);
    assert_eq!(capture.read_bytes(), 0);
    assert_eq!(
        fs::read(root.path.join("actors.ilaf")).map_err(show)?,
        oversized
    );
    let position = ChunkPos { x: -1, z: i32::MAX };
    let absent = observer.capture(Artifact::Chunk(position)).map_err(show)?;
    assert!(matches!(absent.state(), CapturedState::Absent));
    // Generated coordinate namespace, never supplied as an observation path.
    let target = root
        .path
        .join(format!("chunk_{}_{}.ilcf", position.x, position.z));
    fs::create_dir(&target).map_err(show)?;
    let recheck = observer.recheck(&absent).map_err(show)?;
    assert_eq!(recheck.status, RecheckStatus::Unknown);
    let directory = recheck.current;
    assert_eq!(directory.artifact(), Artifact::Chunk(position));
    assert!(
        matches!(directory.state(),CapturedState::Failed {failure:ObservationFailure::UnsafePath,prefix} if prefix.is_empty())
    );
    assert!(target.is_dir());
    Ok(())
}

#[test]
fn selected_plan_and_mark_names_preserve_malformed_raw_bytes_without_issuance() -> Result<(), String>
{
    let root = FixtureRoot::new()?;
    let mut store = HostStore::open(&root.path, HOST).map_err(show)?;
    // Caller-selected labels are not issued, validated or made durable by capture.
    let plan = b"ILJP\x01"; // Deliberately truncated original journal format.
    let mark = b"unvalidated-mark";
    let plan_path = root.path.join("journal_7.iljm");
    let mark_path = root.path.join("journal_7.ilcm");
    fs::write(&plan_path, plan).map_err(show)?;
    fs::write(&mark_path, mark).map_err(show)?;
    let mut observer = ObservationSession::new(&mut store, LIMITS).map_err(show)?;
    for (artifact, expected) in [
        (Artifact::Plan(7), plan.as_slice()),
        (Artifact::Mark(7), mark.as_slice()),
    ] {
        let captured = observer.capture(artifact).map_err(show)?;
        assert_eq!(captured.artifact(), artifact);
        assert!(matches!(captured.state(),CapturedState::Bytes(bytes) if bytes == expected));
        let rechecked = observer.recheck(&captured).map_err(show)?;
        assert_eq!(rechecked.status, RecheckStatus::Unchanged);
        assert!(
            matches!(rechecked.current.state(),CapturedState::Bytes(bytes) if bytes == expected)
        );
    }
    assert_eq!(
        observer.durability_capability(),
        DurabilityCapability::Unsupported
    );
    assert_eq!(fs::read(&plan_path).map_err(show)?, plan);
    assert_eq!(fs::read(&mark_path).map_err(show)?, mark);
    assert_eq!(observer.remaining().operations, 0);
    Ok(())
}
