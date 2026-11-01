//! One source-only connected-custody harness; synthetic transport, original owners.
//! No sealed login evidence, native factory activation or client acceptance.
use super::*;
use std::{
    cell::Cell,
    future::Future,
    path::PathBuf,
    pin::pin,
    task::{Context, Poll, Waker},
};

const LOGS: &[(u8, i32, u8)] = &[(1, 1, 2), (1, 2, 2), (2, 1, 1)];
const STONE: &[(u8, i32, u8)] = &[(3, 1, 2), (3, 2, 2), (3, 1, 3), (3, 1, 1)];
const CAPTURE_BYTES: usize = 65_536;
static NEXT_CONNECTED_ROOT: AtomicU64 = AtomicU64::new(1);

struct OwnedRoot {
    path: PathBuf,
    parent: PathBuf,
    complete: Cell<bool>,
}
impl OwnedRoot {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            let path = parent.join(format!(
                "ironleaf-m1-connected-{}-{}",
                std::process::id(),
                NEXT_CONNECTED_ROOT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    assert_eq!(fs::canonicalize(&path).map_err(show)?, path);
                    return Ok(Self {
                        path,
                        parent,
                        complete: Cell::new(false),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(show(error)),
            }
        }
        Err("bounded connected fixture roots exhausted".into())
    }
    fn store(&self) -> Result<HostStore, String> {
        HostStore::open(
            &self.path,
            ironleaf_storage::RecordLimits {
                maximum_bytes: 1_048_576,
                maximum_entries: 4096,
            },
        )
        .map_err(show)
    }
    fn resident(&self) -> Result<ResidentSurvivalSession, String> {
        earned_resident_from_source_with_store(false, LOGS, STONE, || self.store())
    }
    fn read_target(&self) -> Result<Vec<u8>, String> {
        let path = self.path.join("survival.ilpf");
        let metadata = fs::symlink_metadata(&path).map_err(show)?;
        assert!(metadata.is_file() && !metadata.file_type().is_symlink());
        assert!(metadata.len() <= 1_048_589);
        fs::read(path).map_err(show)
    }
    fn fenced(&self) -> Result<(), String> {
        assert!(self.path.join(".ironleaf-writer.lock").is_file());
        assert!(matches!(
            HostStore::open(
                &self.path,
                ironleaf_storage::RecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_entries: 4096,
                },
            ),
            Err(ironleaf_storage::host::HostError::AlreadyLocked)
        ));
        Ok(())
    }
}
impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if !self.complete.get() {
            eprintln!(
                "connected fixture retained for failure inspection: {:?}",
                self.path
            );
            return;
        }
        // Remove only three known ordinary fixture files after exact root checks.
        // Unknown entries prevent remove_dir; never recurse through a path.
        let safe = fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
            && fs::canonicalize(&self.path)
                .is_ok_and(|p| p == self.path && p.parent() == Some(self.parent.as_path()))
            && self.path.file_name().is_some_and(|name| {
                name.to_str()
                    .is_some_and(|s| s.starts_with("ironleaf-m1-connected-"))
            });
        if safe {
            for name in [
                "survival.ilpf",
                "survival.ilpf.tmp",
                ".ironleaf-writer.lock",
            ] {
                let path = self.path.join(name);
                if fs::symlink_metadata(&path)
                    .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
                {
                    let _ = fs::remove_file(path);
                }
            }
            let _ = fs::remove_dir(&self.path);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Capture {
    bytes: Vec<u8>,
    stamp: SavedSourceStamp,
}
fn capture(
    view: &ControlledSnapshot<'_>,
    policy: &SurvivalSessionPolicy,
) -> Result<Capture, String> {
    let stamp = SavedSourceStamp::observe(view);
    let bytes = capture_encoded(view, &policy.bridge, stamp.fence, policy.limits).map_err(show)?;
    assert!(bytes.len() <= CAPTURE_BYTES);
    assert_eq!(SavedSourceStamp::observe(view), stamp);
    let record = decode_survival_record(&bytes, policy.limits.record).map_err(show)?;
    assert_eq!(record.playable.world_id, policy.input.world_id);
    assert_eq!(record.playable.identities.len(), 1);
    assert_eq!(record.playable.identities[0].key, policy.input.identity);
    Ok(Capture { bytes, stamp })
}
fn current(
    session: &ResidentSurvivalSession,
    policy: &SurvivalSessionPolicy,
) -> Result<Capture, String> {
    capture(&session.shared_snapshot().map_err(show)?, policy)
}
fn connected(
    connection: &Connection<'_>,
    policy: &SurvivalSessionPolicy,
) -> Result<Capture, String> {
    capture(
        &connection
            .bootstrap()
            .gameplay()
            .controlled_snapshot()
            .map_err(show)?,
        policy,
    )
}
fn trusted_policy(session: &ResidentSurvivalSession) -> Result<SurvivalSessionPolicy, String> {
    let policy = &session.parts.policy;
    // Original pre-gameplay trusted inputs, never a policy derived from disk data.
    SurvivalSessionPolicy::try_new(
        policy.input,
        &policy.binding.protected_positions,
        policy.limits,
        policy.motion,
    )
    .map_err(show)
}
fn ready<F: Future>(future: F) -> Result<F::Output, String> {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => Ok(value),
        Poll::Pending => Err("connected immediate terminal case unexpectedly waited".into()),
    }
}
fn until() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

// Reuse the original framed earn/click/mine helpers and the same resident.
// All custody below is acquired by original prepared transactions.
fn earn_retained_roles(
    connection: &mut Connection<'_>,
    trace: &Rc<RefCell<Trace>>,
    sequence: &mut i32,
) -> Result<(), String> {
    earn_table(connection, trace, sequence)?;
    place(connection, trace, position(2, 1, 3), sequence)?;
    assert!(content(trace)?.container_id > 0);
    click(connection, trace, 37, 0, 0, &[(37, None)], item(102, 6))?;
    for cell in 1..=3 {
        click(
            connection,
            trace,
            cell,
            1,
            0,
            &[(cell as usize, item(102, 1))],
            item(102, 6 - cell as u8),
        )?;
    }
    click(connection, trace, 37, 0, 0, &[(37, item(102, 3))], None)?;
    click(connection, trace, 38, 0, 0, &[(38, None)], item(103, 4))?;
    click(
        connection,
        trace,
        5,
        1,
        0,
        &[(5, item(103, 1))],
        item(103, 3),
    )?;
    click(
        connection,
        trace,
        8,
        1,
        0,
        &[(8, item(103, 1)), (0, item(106, 1))],
        item(103, 2),
    )?;
    click(connection, trace, 38, 0, 0, &[(38, item(103, 2))], None)?;
    click(
        connection,
        trace,
        0,
        0,
        0,
        &[
            (0, None),
            (1, None),
            (2, None),
            (3, None),
            (5, None),
            (8, None),
        ],
        item(106, 1),
    )?;
    click(connection, trace, 40, 0, 0, &[(40, item(106, 1))], None)?;
    close_menu(connection, trace)?;
    gameplay(connection, trace, ServerboundGameplay::SelectedSlot(3))?;
    mine(connection, trace, position(3, 1, 2), sequence)?;
    assert_eq!(
        content(trace)?.content.slots[39],
        Some(InventoryStack {
            item_id: 106,
            count: 1,
            damage: Some(1)
        })
    );
    click(
        connection,
        trace,
        37,
        40,
        2,
        &[(37, None), (45, item(103, 2))],
        None,
    )?;
    click(connection, trace, 36, 0, 0, &[(36, None)], item(102, 3))?;
    click(
        connection,
        trace,
        1,
        1,
        0,
        &[(1, item(102, 1))],
        item(102, 2),
    )?;
    assert_eq!(content(trace)?.content.slots[45], item(103, 2));
    assert_eq!(content(trace)?.content.slots[1], item(102, 1));
    assert_eq!(content(trace)?.content.carried, item(102, 2));
    Ok(())
}
fn assert_worn_roles(
    value: &Capture,
    policy: &SurvivalSessionPolicy,
    damage: u32,
) -> Result<(), String> {
    let record = decode_survival_record(&value.bytes, policy.limits.record).map_err(show)?;
    let slots = &record.playable.actors.entries[0].inventory;
    assert_eq!(slots.len(), 42);
    assert_eq!(slots[36].map(|s| (s.item, s.count)), Some((102, 1)));
    assert_eq!(slots[40].map(|s| (s.item, s.count)), Some((103, 2)));
    assert_eq!(slots[41].map(|s| (s.item, s.count)), Some((102, 2)));
    assert_eq!(
        slots[3].and_then(|s| s.wear).map(|w| w.damage),
        Some(damage)
    );
    assert_eq!(record.ledger.tools[0].spent_wear, u64::from(damage));
    assert!(
        record
            .playable
            .world
            .entries
            .contains(&(LocalBlockPos { x: 2, y: 1, z: 3 }, BlockState(14),))
    );
    assert!(value.stamp.motion.is_some());
    Ok(())
}
fn cancel_release(
    connection: Connection<'_>,
    policy: &SurvivalSessionPolicy,
    before: &Capture,
) -> Result<(), String> {
    let stop = ironleaf_attempt_budget_candidate::Cancellation::new();
    stop.cancel();
    let failures = Cell::new(0);
    let deadline = until();
    let (connection, result) = ready(crate::session_loop::drive_connection(
        connection,
        Instant::now(),
        deadline,
        Some(&stop),
        || failures.set(failures.get() + 1),
    ))?;
    assert!(result.is_ok());
    assert_eq!(failures.get(), 0);
    assert!(!connection.is_closed());
    assert_eq!(connected(&connection, policy)?, *before);
    let connection = match connection.release_closed() {
        Err((connection, None)) => connection,
        _ => return Err("open connection released its resident borrow".into()),
    };
    let cancelled = ironleaf_attempt_budget_candidate::Cancellation::new();
    let (connection, result) = ready(crate::session_loop::quiesce_connection(
        connection,
        deadline,
        &[],
        result,
        Some(&stop),
        &cancelled,
    ))?;
    // Script deliberately has no native final-frame hooks. Do not fabricate one.
    assert_eq!(
        result,
        Err(crate::launch::LaunchError::Runtime(
            "final disconnect frame drain unconfirmed"
        ))
    );
    assert!(connection.is_closed() && cancelled.is_cancelled());
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    Ok(())
}
fn checkpoint_reopen(
    root: &OwnedRoot,
    mut session: ResidentSurvivalSession,
    policy: SurvivalSessionPolicy,
    before: &Capture,
) -> Result<(), String> {
    assert_eq!(current(&session, &policy)?, *before);
    let old_request = session.controlled_request().map_err(show)?;
    let expected = session.last_confirmed_generation().unwrap_or(0) + 1;
    let publication = session.checkpoint(until());
    let file = root.read_target()?;
    assert!(file.len() >= 13);
    assert_eq!(&file[13..], before.bytes.as_slice());
    assert_eq!(
        u64::from_be_bytes(file[5..13].try_into().map_err(show)?),
        expected
    );
    #[cfg(unix)]
    {
        assert_eq!(publication.map_err(show)?.generation(), expected);
        assert_eq!(session.last_confirmed_generation(), Some(expected));
        assert_eq!(current(&session, &policy)?, *before);
        drop(session);
        assert!(!root.path.join(".ironleaf-writer.lock").exists());
        let mut reopened =
            ResidentSurvivalSession::load_confirmed(root.store()?, policy, expected, until())
                .map_err(show)?;
        assert_eq!(reopened.last_confirmed_generation(), Some(expected));
        let reopened_baseline = current(&reopened, &reopened.parts.policy)?;
        assert_eq!(reopened_baseline.bytes, before.bytes);
        assert!(matches!(
            reopened.prepare_controlled_inventory(old_request, ControlledAction::Close),
            Err(SessionError::Authority(ControlledError::Stale))
        ));
        assert_eq!(
            current(&reopened, &reopened.parts.policy)?,
            reopened_baseline
        );
        let fresh = reopened.controlled_request().map_err(show)?;
        let prepared = reopened
            .prepare_controlled_inventory(fresh, ControlledAction::Close)
            .map_err(show)?;
        drop(prepared);
        assert_eq!(
            current(&reopened, &reopened.parts.policy)?,
            reopened_baseline
        );
        drop(reopened);
        assert!(!root.path.join(".ironleaf-writer.lock").exists());
    }
    #[cfg(not(unix))]
    {
        let _ = old_request;
        assert!(matches!(publication, Err(SessionError::Unconfirmed)));
        assert!(session.is_frozen());
        assert_eq!(
            session.outcome(),
            PublicationOutcome::VisibleUnconfirmed {
                generation: expected
            }
        );
        assert_eq!(session.last_confirmed_generation(), None);
        assert_eq!(current(&session, &policy)?, *before);
        assert!(matches!(
            session.checkpoint(until()),
            Err(SessionError::Frozen)
        ));
        drop(session);
        root.fenced()?;
    }
    Ok(())
}

#[test]
fn m1_connected_cancelled_borrow_checkpoint_reopen() -> Result<(), String> {
    let root = OwnedRoot::new()?;
    let mut session = root.resident()?;
    let policy = trusted_policy(&session)?;
    let (mut connection, trace) = connect(&mut session)?;
    earn_retained_roles(&mut connection, &trace, &mut 0)?;
    let before = connected(&connection, &policy)?;
    assert_worn_roles(&before, &policy, 1)?;
    cancel_release(connection, &policy, &before)?;
    assert_eq!(session.last_confirmed_generation(), None);
    assert_eq!(session.outcome(), PublicationOutcome::NeverAttempted);
    checkpoint_reopen(&root, session, policy, &before)?;
    root.complete.set(true);
    Ok(())
}

#[test]
fn m1_connected_failed_output_checkpoint_reopen() -> Result<(), String> {
    let root = OwnedRoot::new()?;
    let mut session = root.resident()?;
    let policy = trusted_policy(&session)?;
    let (mut connection, trace) = connect(&mut session)?;
    let mut sequence = 0;
    earn_retained_roles(&mut connection, &trace, &mut sequence)?;
    let target = position(3, 2, 2);
    let packed =
        ironleaf_java::packed_position::pack(target.x, target.y, target.z).map_err(show)?;
    sequence += 1;
    gameplay(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: packed,
            face: 1,
            sequence,
        }),
    )?;
    connection.tick().map_err(show)?;
    pump(&mut connection)?;
    sequence += 1;
    let finish = ServerboundGameplay::Action(PlayerAction {
        action: 3,
        packed_position: packed,
        face: 1,
        sequence,
    });
    let payload = gameplay::encode_serverbound(
        &finish,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    let frame = encode_uncompressed(
        finish.id(),
        payload.as_bytes(),
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    let drained = trace.borrow().output.len();
    trace.borrow_mut().write_cap = 1;
    trace.borrow_mut().incoming.push_back(frame);
    for _ in 0..128 {
        connection.poll().map_err(show)?;
        if trace.borrow().output.len() > drained {
            break;
        }
    }
    assert_eq!(trace.borrow().output.len() - drained, 1);
    let before = connected(&connection, &policy)?;
    assert_worn_roles(&before, &policy, 2)?;
    let committed = decode_survival_record(&before.bytes, policy.limits.record).map_err(show)?;
    assert!(
        !committed
            .playable
            .world
            .entries
            .iter()
            .any(|(p, _)| { (p.x, p.y, p.z) == (3, 2, 2) })
    );
    assert_eq!(committed.ground.entries.len(), 1);
    assert_eq!(committed.ground.entries[0].stack.item, 105);
    assert_eq!(committed.ground.entries[0].stack.count, 1);
    trace.borrow_mut().write_cap = 0;
    connection.poll().map_err(show)?;
    assert!(connection.observation().pending_output_bytes > 0);
    assert_eq!(connected(&connection, &policy)?, before);
    trace.borrow_mut().fail_writes = true;
    let reports = Cell::new(0);
    let deadline = until();
    let (connection, result) = ready(crate::session_loop::drive_connection(
        connection,
        Instant::now(),
        deadline,
        None,
        || reports.set(reports.get() + 1),
    ))?;
    let expected = Err(crate::launch::LaunchError::Runtime(
        "bounded connection refused; see session diagnostic",
    ));
    assert_eq!(result, expected);
    assert_eq!(reports.get(), 1);
    assert!(connection.is_closed());
    let cancelled = ironleaf_attempt_budget_candidate::Cancellation::new();
    let (connection, result) = ready(crate::session_loop::quiesce_connection(
        connection,
        deadline,
        &[],
        result,
        None,
        &cancelled,
    ))?;
    assert_eq!(result, expected);
    assert!(cancelled.is_cancelled());
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    assert_eq!(current(&session, &policy)?, before);
    assert_eq!(session.last_confirmed_generation(), None);
    checkpoint_reopen(&root, session, policy, &before)?;
    root.complete.set(true);
    Ok(())
}

#[cfg(unix)]
#[test]
fn m1_connected_retained_temporary_preserves_uncertainty() -> Result<(), String> {
    let root = OwnedRoot::new()?;
    let mut session = root.resident()?;
    let policy = trusted_policy(&session)?;
    assert_eq!(session.checkpoint(until()).map_err(show)?.generation(), 1);
    let previous = root.read_target()?;
    let (mut connection, trace) = connect(&mut session)?;
    earn_retained_roles(&mut connection, &trace, &mut 0)?;
    let current_capture = connected(&connection, &policy)?;
    assert_worn_roles(&current_capture, &policy, 1)?;
    assert_ne!(&previous[13..], current_capture.bytes.as_slice());
    cancel_release(connection, &policy, &current_capture)?;
    let temp = root.path.join("survival.ilpf.tmp");
    let sentinel = b"owned m1 uncertain temp";
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(show)?;
        file.write_all(sentinel).map_err(show)?;
    }
    assert!(matches!(
        session.checkpoint(until()),
        Err(SessionError::Store(_))
    ));
    assert!(session.is_frozen());
    assert_eq!(session.last_confirmed_generation(), Some(1));
    assert_eq!(
        session.outcome(),
        PublicationOutcome::StoreRefusedOrUncertain
    );
    assert_eq!(current(&session, &policy)?, current_capture);
    assert_eq!(root.read_target()?, previous);
    assert_eq!(fs::read(&temp).map_err(show)?, sentinel);
    assert!(matches!(
        session.checkpoint(until()),
        Err(SessionError::Frozen)
    ));
    drop(session);
    root.fenced()?;
    assert_eq!(root.read_target()?, previous);
    assert_eq!(fs::read(&temp).map_err(show)?, sentinel);
    root.complete.set(true);
    Ok(())
}

#[cfg(all(feature = "native-http", unix))]
#[test]
fn closed_release_store_refusal_retains_real_writer_marker() -> Result<(), String> {
    let root = OwnedRoot::new()?;
    let mut resident = root.resident()?;
    assert_eq!(resident.checkpoint(until()).map_err(show)?.generation(), 1);
    let previous = root.read_target()?;
    let (receiver, arm) = crate::controlled_resident_loop::test_channel(until());
    let (mut connection, _trace) = connect_impl(&mut resident, Some(arm))?;
    let temp = root.path.join("survival.ilpf.tmp");
    let sentinel = b"owned release checkpoint sentinel";
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(show)?;
        file.write_all(sentinel).map_err(show)?;
    }
    connection.close();
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    assert!(matches!(
        receiver.take(),
        Some(Err(SessionError::Store(
            ironleaf_storage::host::survival::SurvivalHostError::Host(
                ironleaf_storage::host::HostError::TempExists
            )
        )))
    ));
    assert!(resident.is_frozen());
    assert_eq!(resident.last_confirmed_generation(), Some(1));
    assert_eq!(
        resident.outcome(),
        PublicationOutcome::StoreRefusedOrUncertain
    );
    drop(resident);
    root.fenced()?;
    assert_eq!(root.read_target()?, previous);
    assert_eq!(fs::read(&temp).map_err(show)?, sentinel);
    root.complete.set(true);
    Ok(())
}
