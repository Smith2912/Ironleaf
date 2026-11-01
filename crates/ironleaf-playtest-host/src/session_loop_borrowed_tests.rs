//! Synthetic same-resident custody tests of the actual generic post-auth loop.
//! No authentication evidence, registry qualification or durable save is made.
use super::*;
use ironleaf_host::{
    candidate_bootstrap::{
        BootstrapLimits, BootstrapSpec, CandidateBootstrap, MAXIMUM_BOOTSTRAP_BYTES,
    },
    candidate_chunk::{
        CHUNK_CELLS, CandidateChunkLimits, FINITE_CHUNK_COMPARISONS, FiniteCandidateChunkLimits,
    },
    diagnostic_connection::BoundedConnection,
    gameplay_slice::{GameplaySliceLimits, MenuWireDeclaration},
    survival_projection::FiniteSurvivalBindings,
};
use ironleaf_integration::{
    fractional_survival::ControlledMiningRules,
    mining_progress::MiningTiming,
    section_projection::{ProjectionCredits, StateMapping},
};
use ironleaf_java::driver::{
    BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult,
};
use std::{
    cell::Cell,
    fs,
    future::Future,
    pin::pin,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    task::{Context, Poll, Waker},
    time::Duration,
};

static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl fmt::Debug) -> String {
    format!("{error:?}")
}
fn resident() -> Result<ResidentSurvivalSession, String> {
    let timing = MiningTiming::new(1, 1).map_err(show)?;
    let (owner, policy) = saved_stamp_tests::fixture_with_config(|config| {
        config.with_mining(ControlledMiningRules {
            log: timing,
            wooden_stone: timing,
            stone_stone: timing,
            pickup_delay: 0,
        })
    })?;
    let owner = owner
        .with_policy(ironleaf_session_policy::SessionPolicy::Railway60)
        .map_err(show)?;
    assert_eq!(
        owner.policy(),
        ironleaf_session_policy::SessionPolicy::Railway60
    );
    owner
        .controlled_mining_progress()
        .map_err(|error| format!("driver fixture mining progress: {error:?}"))?;
    for _ in 0..32 {
        let root = std::env::temp_dir().join(format!(
            "ironleaf-driver-{}-{}",
            std::process::id(),
            NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&root) {
            Ok(()) => {
                return ResidentSurvivalSession::adopt_initial(
                    HostStore::open(
                        &root,
                        ironleaf_storage::RecordLimits {
                            maximum_bytes: 1_048_576,
                            maximum_entries: 4096,
                        },
                    )
                    .map_err(show)?,
                    owner,
                    policy,
                    Instant::now() + Duration::from_secs(20),
                )
                .map_err(show);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(show(error)),
        }
    }
    Err("bounded fixture roots exhausted".into())
}

#[derive(Default)]
struct Trace {
    drops: Cell<usize>,
    io: Cell<usize>,
    reports: Cell<usize>,
}
struct FaultTransport(Rc<Trace>);
impl Drop for FaultTransport {
    fn drop(&mut self) {
        self.0.drops.set(self.0.drops.get() + 1);
    }
}
impl CandidateTransport for FaultTransport {
    fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.0.io.set(self.0.io.get() + 1);
        Err(TransportFault)
    }
    fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
        self.0.io.set(self.0.io.get() + 1);
        Err(TransportFault)
    }
}
impl BoundedTransport for FaultTransport {
    fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
        self.0.io.set(self.0.io.get() + 1);
        Err(TransportFault)
    }
    fn write_shutdown(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
        self.0.io.set(self.0.io.get() + 1);
        Err(TransportFault)
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        self.0.io.set(self.0.io.get() + 1);
        Err(TransportFault)
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        self.0.io.set(self.0.io.get() + 1);
        Err(TransportFault)
    }
}
fn connection<'a>(
    resident: &'a mut ResidentSurvivalSession,
    trace: Rc<Trace>,
    until: Instant,
) -> Result<BoundedConnection<FaultTransport, ResidentAuthority<'a>>, String> {
    let profile = resident.shared_snapshot().map_err(show)?.config().profile();
    let mapping: Vec<_> = [0, 10, 11, 12, 13, 14, 99]
        .map(|state| StateMapping {
            state: BlockState(state),
            external_id: state as i32,
        })
        .into();
    let bindings =
        FiniteSurvivalBindings::new(profile, [101, 102, 103, 104, 105, 106, 107], &mapping)
            .map_err(show)?;
    let authority = resident
        .borrow_checked([92; 16], ironleaf_session_policy::SessionPolicy::Railway60)
        .map_err(show)?;
    let bootstrap = CandidateBootstrap::new_controlled_motion(
        authority,
        bindings,
        MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?,
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 0,
        },
        BootstrapLimits {
            maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
            chunk: CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: CHUNK_CELLS,
                maximum_comparisons: 196608,
            },
            gameplay: GameplaySliceLimits {
                gameplay: ironleaf_java::gameplay::GameplayLimits {
                    maximum_payload_bytes: 64,
                },
                inventory: ironleaf_java::gameplay_inventory::InventoryLimits {
                    maximum_payload_bytes: 512,
                },
            },
        },
        FiniteCandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: CHUNK_CELLS,
            maximum_comparisons: FINITE_CHUNK_COMPARISONS,
        },
        &mut ProjectionCredits {
            cells: CHUNK_CELLS,
            comparisons: FINITE_CHUNK_COMPARISONS,
        },
    )
    .map_err(show)?;
    let (configuration, _) = crate::assembly::assemble()?;
    BoundedConnection::new_bounded(FaultTransport(trace), configuration, bootstrap, until)
        .map_err(show)
}
fn ready<F: Future>(future: F) -> Result<F::Output, String> {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => Ok(value),
        Poll::Pending => Err("immediate custody case unexpectedly waited".into()),
    }
}

#[test]
fn actual_driver_cancel_retains_open_resident_then_quiescence_closes_and_releases()
-> Result<(), String> {
    let mut resident = resident()?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    let trace = Rc::new(Trace::default());
    let started = Instant::now();
    let until = started + Duration::from_secs(30);
    let connection = connection(&mut resident, trace.clone(), until)?;
    let stop = ironleaf_attempt_budget_candidate::Cancellation::new();
    stop.cancel();
    let (connection, outcome) = ready(crate::session_loop::drive_connection(
        connection,
        started,
        until,
        Some(&stop),
        || trace.reports.set(trace.reports.get() + 1),
    ))?;
    assert!(outcome.is_ok());
    assert!(!connection.is_closed());
    assert_eq!(
        (trace.io.get(), trace.drops.get(), trace.reports.get()),
        (0, 0, 0)
    );
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        before
    );
    // An open release refuses with the complete same connection and borrow.
    let connection = match connection.release_closed() {
        Err((connection, None)) => connection,
        _ => return Err("open borrowed release lost custody".into()),
    };
    let cancel = ironleaf_attempt_budget_candidate::Cancellation::new();
    let (connection, outcome) = ready(crate::session_loop::quiesce_connection(
        connection,
        until,
        &[],
        outcome,
        Some(&stop),
        &cancel,
    ))?;
    assert!(outcome.is_ok());
    assert!(connection.is_closed());
    assert!(cancel.is_cancelled());
    assert_eq!((trace.io.get(), trace.drops.get()), (0, 1));
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    assert_eq!(resident.parts.confirmed_generation, None);
    Ok(())
}

#[test]
fn actual_driver_output_failure_returns_same_resident_and_preserves_refusal() -> Result<(), String>
{
    let mut resident = resident()?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    let trace = Rc::new(Trace::default());
    let started = Instant::now();
    let until = started
        + Duration::from_secs(ironleaf_session_policy::SessionPolicy::Railway60.whole_seconds());
    let connection = connection(&mut resident, trace.clone(), until)?;
    assert!(connection.work_deadline() > Instant::now());
    let (connection, outcome) = ready(crate::session_loop::drive_connection(
        connection,
        started,
        until,
        None,
        || trace.reports.set(trace.reports.get() + 1),
    ))?;
    assert!(trace.io.get() > 0);
    assert_eq!(
        outcome,
        Err(crate::launch::LaunchError::Runtime(
            "bounded connection refused; see session diagnostic"
        ))
    );
    assert!(connection.is_closed());
    assert_eq!(trace.reports.get(), 1);
    assert_eq!(trace.drops.get(), 1);
    assert_eq!(
        SavedSourceStamp::observe(
            &connection
                .bootstrap()
                .gameplay()
                .controlled_snapshot()
                .map_err(show)?
        ),
        before
    );
    let cancel = ironleaf_attempt_budget_candidate::Cancellation::new();
    let (connection, outcome) = ready(crate::session_loop::quiesce_connection(
        connection,
        until,
        &[],
        outcome,
        None,
        &cancel,
    ))?;
    assert_eq!(
        outcome,
        Err(crate::launch::LaunchError::Runtime(
            "bounded connection refused; see session diagnostic"
        ))
    );
    connection
        .release_closed()
        .map_err(|(_, error)| show(error))?;
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    assert_eq!(resident.parts.confirmed_generation, None);
    Ok(())
}

#[test]
fn actual_quiescence_output_failure_returns_resident_without_a_save_claim() -> Result<(), String> {
    let mut resident = resident()?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    for prior in [
        Ok(()),
        Err(crate::launch::LaunchError::Runtime("prior refusal")),
    ] {
        let trace = Rc::new(Trace::default());
        let until = Instant::now() + Duration::from_secs(30);
        let connection = connection(&mut resident, trace.clone(), until)?;
        let expected = if prior.is_ok() {
            "terminal retained output drain unconfirmed"
        } else {
            "prior refusal"
        };
        let cancel = ironleaf_attempt_budget_candidate::Cancellation::new();
        let (connection, outcome) = ready(crate::session_loop::quiesce_connection(
            connection,
            until,
            &[],
            prior,
            None,
            &cancel,
        ))?;
        assert_eq!(outcome, Err(crate::launch::LaunchError::Runtime(expected)));
        assert!(connection.is_closed());
        assert!(cancel.is_cancelled());
        assert_eq!(trace.drops.get(), 1);
        connection
            .release_closed()
            .map_err(|(_, error)| show(error))?;
        assert_eq!(
            SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
            before
        );
        assert_eq!(resident.parts.confirmed_generation, None);
    }
    Ok(())
}

// Native caller seam: synthetic transport, actual shared terminal composition.
// This never constructs a DeclaredAdmission or sealed service/native evidence.
#[test]
fn shared_controlled_tail_stopped_before_play_releases_original_resident() -> Result<(), String> {
    let mut resident = resident()?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    let request = resident.controlled_request().map_err(show)?;
    let trace = Rc::new(Trace::default());
    let started = Instant::now();
    let policy = ironleaf_session_policy::SessionPolicy::Railway60;
    let until = started + Duration::from_secs(policy.whole_seconds());
    let window = crate::session_window::SessionWindow::checked(
        started,
        started + Duration::from_secs(10),
        until,
        policy,
        started,
    )
    .map_err(show)?;
    let stop = ironleaf_attempt_budget_candidate::Cancellation::new();
    stop.cancel();
    let cancellation = ironleaf_attempt_budget_candidate::Cancellation::new();
    let frame = crate::session_loop::fixed_shutdown_frame().map_err(show)?;
    {
        let connection = connection(&mut resident, trace.clone(), until)?;
        let outcome = ready(crate::session_loop::drive_controlled_connection(
            connection,
            window,
            &frame,
            Some(&stop),
            &cancellation,
            || trace.reports.set(trace.reports.get() + 1),
        ))?;
        match outcome {
            crate::session_loop::ControlledConnectionOutcome::Released { result } => {
                assert!(result.is_ok())
            }
            _ => return Err("shared stopped tail did not release".into()),
        }
    }
    assert_eq!(
        (trace.io.get(), trace.drops.get(), trace.reports.get()),
        (0, 1, 0)
    );
    assert!(cancellation.is_cancelled());
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    assert_ne!(resident.controlled_request().map_err(show)?, request);
    assert_eq!(resident.parts.confirmed_generation, None);
    Ok(())
}

#[test]
fn shared_controlled_tail_output_failure_preserves_original_semantic_result() -> Result<(), String>
{
    let mut resident = resident()?;
    let before = SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    let request = resident.controlled_request().map_err(show)?;
    let trace = Rc::new(Trace::default());
    let started = Instant::now();
    let policy = ironleaf_session_policy::SessionPolicy::Railway60;
    let until = started + Duration::from_secs(policy.whole_seconds());
    let window = crate::session_window::SessionWindow::checked(
        started,
        started + Duration::from_secs(10),
        until,
        policy,
        started,
    )
    .map_err(show)?;
    let cancellation = ironleaf_attempt_budget_candidate::Cancellation::new();
    let frame = crate::session_loop::fixed_shutdown_frame().map_err(show)?;
    {
        let connection = connection(&mut resident, trace.clone(), until)?;
        assert!(connection.work_deadline() > Instant::now());
        let outcome = ready(crate::session_loop::drive_controlled_connection(
            connection,
            window,
            &frame,
            None,
            &cancellation,
            || trace.reports.set(trace.reports.get() + 1),
        ))?;
        match outcome {
            crate::session_loop::ControlledConnectionOutcome::Released { result } => assert_eq!(
                result,
                Err(crate::launch::LaunchError::Runtime(
                    "bounded connection refused; see session diagnostic"
                )),
            ),
            _ => return Err("shared refused tail did not release".into()),
        }
    }
    assert!(trace.io.get() > 0);
    assert_eq!((trace.drops.get(), trace.reports.get()), (1, 1));
    assert!(cancellation.is_cancelled());
    assert_eq!(
        SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),
        before
    );
    assert_ne!(resident.controlled_request().map_err(show)?, request);
    assert_eq!(resident.parts.confirmed_generation, None);
    Ok(())
}
