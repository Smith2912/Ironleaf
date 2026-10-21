//! Shared original accepted-socket session loop. Front ends own launch policy;
//! no listener, authentication receipt factory, runtime or persistent store here.
use crate::{
    handshake_pump::{HandshakePump, Progress as HandshakeProgress},
    launch::LaunchError,
    session_pipeline,
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::{HelloStep, ListenerSessionOwner, PendingSocketLogin};
use ironleaf_host::{
    candidate_bootstrap::{BootstrapError, CandidateBootstrap},
    diagnostic_connection::{DiagnosticError, DiagnosticProgress},
    tick_scheduler::{SessionTickDriver, TickDecision},
    uuid_allowlist::UuidAllowlist,
};
use ironleaf_java::configuration_exchange::ConfigurationExchange;
use ironleaf_native_offline_candidate::NativeLogin;
use std::{
    net::TcpStream,
    time::{Duration, Instant},
};
const MAXIMUM_POLLS: usize = 4096;
const PAUSE: Duration = Duration::from_millis(10);
fn fresh(deadline: Instant) -> Result<(), LaunchError> {
    if Instant::now() >= deadline {
        Err(LaunchError::Runtime("original deadline expired"))
    } else {
        Ok(())
    }
}
fn check_stop(stop: Option<&Cancellation>) -> Result<(), LaunchError> {
    if stop.is_some_and(Cancellation::is_cancelled) {
        Err(LaunchError::Runtime("development stop requested"))
    } else {
        Ok(())
    }
}
pub(crate) struct SessionInput<'a> {
    pub stream: TcpStream,
    pub login: NativeLogin,
    pub plan: ironleaf_cipher_cutover_candidate::SessionPlan,
    pub configuration: ConfigurationExchange,
    pub bootstrap: CandidateBootstrap,
    pub membership: &'a UuidAllowlist,
    pub started: Instant,
    pub auth_deadline: Instant,
    pub whole_deadline: Instant,
    pub resumed: Option<&'a ironleaf_host::session_custody::SessionCustody>,
    pub maximum_bootstrap_bytes: usize,
}
pub(crate) async fn run(
    input: SessionInput<'_>,
    stop: Option<&Cancellation>,
) -> Result<
    (
        ironleaf_host::session_custody::SessionCustody,
        Result<(), LaunchError>,
    ),
    LaunchError,
> {
    let SessionInput {
        stream,
        login,
        plan,
        configuration,
        bootstrap,
        membership,
        started,
        auth_deadline,
        whole_deadline,
        resumed,
        maximum_bootstrap_bytes,
    } = input;
    let policy = bootstrap.policy();
    eprintln!(
        "Original session policy profile={} whole_seconds={} envelopes={} frames={} polls={} cipher_updates={} cipher_bytes_per_direction={}",
        policy.label(),
        policy.whole_seconds(),
        policy.envelopes(),
        policy.frames(),
        policy.polls(),
        policy.cipher_updates(),
        policy.cipher_bytes()
    );
    check_stop(stop)?;
    let body = ironleaf_java::play_disconnect::encode_literal("Private playtest finished")
        .map_err(|_| LaunchError::Runtime("fixed disconnect literal rejected"))?;
    let shutdown_frame = ironleaf_wire::frame::encode_uncompressed(
        ironleaf_java::play_disconnect::PACKET_ID,
        &body,
        ironleaf_wire::frame::FrameLimits {
            maximum_body_bytes: 511,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(|_| LaunchError::Runtime("fixed disconnect framing rejected"))?;
    let listener_session = ListenerSessionOwner::new();
    let cancellation = Cancellation::new();
    let mut pending = PendingSocketLogin::new_with_plan(
        stream,
        login,
        plan,
        cancellation.clone(),
        &listener_session,
    )
    .map_err(|_| LaunchError::Runtime("same-socket login custody rejected"))?;
    let mut parsed = false;
    for _ in 0..MAXIMUM_POLLS {
        check_stop(stop)?;
        fresh(auth_deadline)?;
        match pending
            .poll_hello()
            .map_err(|_| LaunchError::Runtime("login introduction rejected"))?
        {
            HelloStep::Parsed => {
                parsed = true;
                break;
            }
            HelloStep::Pending => tokio::time::sleep(PAUSE).await,
        }
    }
    if !parsed {
        return Err(LaunchError::Runtime(
            "login introduction poll budget exhausted",
        ));
    }
    let mut owner = pending
        .into_auth()
        .map_err(|_| LaunchError::Runtime("same-socket auth transfer rejected"))?;
    // Write the actual retained challenge and process its response on this
    // socket before service/hash/session transfer can require the cipher pair.
    let mut pump = HandshakePump::new(auth_deadline);
    loop {
        check_stop(stop)?;
        let step = pump.poll(Instant::now(), cancellation.is_cancelled(), || {
            let step = owner
                .poll_io()
                .map_err(|_| LaunchError::Runtime("retained handshake rejected"))?;
            Ok(if step.closed {
                HandshakeProgress::Closed
            } else if step.cipher_ready {
                HandshakeProgress::Ready
            } else {
                HandshakeProgress::Pending
            })
        });
        match step {
            Ok(HandshakeProgress::Ready) => {
                if cancellation.is_cancelled() || fresh(auth_deadline).is_err() {
                    owner.transport_fault();
                    cancellation.cancel();
                    return Err(LaunchError::Runtime(
                        "original auth deadline or cancellation refused readiness",
                    ));
                }
                break;
            }
            Ok(HandshakeProgress::Pending) => {
                tokio::time::sleep(
                    PAUSE.min(auth_deadline.saturating_duration_since(Instant::now())),
                )
                .await;
            }
            Err(error) => {
                owner.transport_fault();
                cancellation.cancel();
                return Err(error);
            }
            Ok(HandshakeProgress::Closed) => {
                owner.transport_fault();
                cancellation.cancel();
                return Err(LaunchError::Runtime(
                    "handshake did not reach cipher readiness",
                ));
            }
        }
    }
    let transfer = session_pipeline::run_bounded(
        &mut owner,
        configuration,
        bootstrap,
        membership,
        resumed,
        maximum_bootstrap_bytes,
    );
    let transferred = if let Some(stop) = stop {
        let budget =
            ironleaf_attempt_budget_candidate::AttemptBudget::new(auth_deadline, stop.clone())
                .map_err(|_| LaunchError::Runtime("development stop requested"))?;
        budget
            .supervise(transfer)
            .await
            .map_err(|_| LaunchError::Runtime("development authentication stopped or expired"))?
    } else {
        transfer.await
    };
    let (connection, verified_uuid) = transferred.map_err(|error| {
        eprintln!(
            "Original login diagnostic stage=bounded-session-transfer category={}",
            session_pipeline::admission_category(error)
        );
        LaunchError::Runtime("sealed bounded session transfer rejected")
    })?;
    // Clone readonly witnesses before poll can fail closed and drop the transport.
    let transport = connection
        .transport()
        .ok_or(LaunchError::Runtime("transport missing"))?;
    let usage_witness = transport.usage_witness();
    let failure_witness = transport.failure_witness();
    let (connection, result) = drive_connection(
        connection,
        started,
        whole_deadline,
        stop,
        || {
            let usage = usage_witness.get();
            let (operation, category) = failure_witness.labels();
            eprintln!(
                "Original transport diagnostic operation={} category={} usage=last-observed incoming_updates={} incoming_bytes={} outgoing_updates={} outgoing_bytes={}",
                operation, category,
                usage.incoming().updates(), usage.incoming().bytes(),
                usage.outgoing().updates(), usage.outgoing().bytes(),
            );
        },
    )
    .await;
    let finished = finish_connection(
        connection,
        whole_deadline,
        &shutdown_frame,
        result,
        stop,
        &cancellation,
        verified_uuid,
    )
    .await;
    drop(owner);
    finished
}

/// Drive an already admitted connection without taking over its authority.
/// Every run outcome returns the complete same typed connection for terminal
/// handling. Neither a protocol failure nor cancellation retires its model.
pub(crate) async fn drive_connection<T, A, F>(
    mut connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    started: Instant,
    whole_deadline: Instant,
    stop: Option<&Cancellation>,
    report_transport_failure: F,
) -> (
    ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    Result<(), LaunchError>,
)
where
    T: ironleaf_java::driver::BoundedTransport,
    A: ironleaf_host::session_authority::SessionAuthority,
    F: Fn(),
{
    let policy = connection.bootstrap().policy();
    let play_deadline = whole_deadline - crate::config::TERMINAL_SAVE_RESERVE;
    let result = async {
        let deadline_ns = u64::try_from(whole_deadline.duration_since(started).as_nanos())
            .map_err(|_| LaunchError::Runtime("scheduler deadline overflow"))?;
        let mut scheduler = SessionTickDriver::new(0, deadline_ns, 50_000_000)
            .map_err(|_| LaunchError::Runtime("finite scheduler rejected"))?;
        eprintln!(
            "{}",
            crate::session_diagnostics::line(
                "session-entered",
                None,
                connection.observation(),
                connection.diagnostics()
            )
        );
        for _ in 0..policy.polls() {
            if stop.is_some_and(Cancellation::is_cancelled) {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line(
                        "development-stop",
                        None,
                        connection.observation(),
                        connection.diagnostics()
                    )
                );
                return Ok(());
            }
            if Instant::now() >= play_deadline.min(connection.work_deadline()) {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line(
                        "play-deadline",
                        None,
                        connection.observation(),
                        connection.diagnostics()
                    )
                );
                return Ok(());
            }
            fresh(whole_deadline)?;
            let before = (connection.observation(), connection.diagnostics());
            let progress = connection.poll().map_err(|error| {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line(
                        "poll-refused",
                        Some(&error),
                        connection.observation(),
                        connection.diagnostics()
                    )
                );
                report_transport_failure();
                LaunchError::Runtime("bounded connection refused; see session diagnostic")
            })?;
            let after = (connection.observation(), connection.diagnostics());
            if crate::session_diagnostics::changed(before, after) {
                eprintln!(
                    "{}",
                    crate::session_diagnostics::line("progress", None, after.0, after.1)
                );
            }
            match progress {
                DiagnosticProgress::Closed | DiagnosticProgress::Quiesced => return Ok(()),
                DiagnosticProgress::Pending
                | DiagnosticProgress::Input
                | DiagnosticProgress::Output => {}
            }
            let elapsed_ns = u64::try_from(started.elapsed().as_nanos())
                .map_err(|_| LaunchError::Runtime("scheduler timestamp overflow"))?;
            let ready = connection.scheduling_ready();
            let decision = scheduler
                .poll(
                    elapsed_ns,
                    ready,
                    connection.bootstrap().gameplay().ground_tick(),
                )
                .map_err(|_| LaunchError::Runtime("session scheduler refused"))?;
            if decision == TickDecision::Expired {
                return Err(LaunchError::Runtime("original deadline expired"));
            }
            if matches!(decision, TickDecision::Ready(_))
                && connection.bootstrap().ready_for_actions()
                && connection.bootstrap().queued_bootstrap() == 0
                && connection.bootstrap().gameplay().queued_outputs() == 0
            {
                fresh(whole_deadline)?;
                match connection.tick() {
                    Ok(_) => {}
                    Err(DiagnosticError::Bootstrap(BootstrapError::OutputPending)) => {}
                    Err(error) => {
                        eprintln!(
                            "{}",
                            crate::session_diagnostics::line(
                                "tick-refused",
                                Some(&error),
                                connection.observation(),
                                connection.diagnostics()
                            )
                        );
                        return Err(LaunchError::Runtime("bounded model tick rejected"));
                    }
                }
            }
            let wake_at_ns = match decision {
                TickDecision::Wait { wake_at_ns } => wake_at_ns,
                TickDecision::Ready(batch) => batch.wake_at_ns,
                TickDecision::Expired => {
                    return Err(LaunchError::Runtime("original deadline expired"));
                }
            };
            let pause = Duration::from_nanos(wake_at_ns)
                .saturating_sub(started.elapsed())
                .min(whole_deadline.saturating_duration_since(Instant::now()))
                .min(PAUSE);
            tokio::time::sleep(pause).await;
        }
        eprintln!(
            "{}",
            crate::session_diagnostics::line(
                "session-poll-limit",
                None,
                connection.observation(),
                connection.diagnostics()
            )
        );
        Err(LaunchError::Runtime("whole-session poll budget exhausted"))
    }
    .await;
    (connection, result)
}

async fn finish_connection<T: ironleaf_java::driver::BoundedTransport>(
    connection: ironleaf_host::diagnostic_connection::BoundedConnection<T>,
    whole_deadline: Instant,
    shutdown_frame: &[u8],
    result: Result<(), LaunchError>,
    stop: Option<&Cancellation>,
    cancellation: &Cancellation,
    verified_uuid: [u8; 16],
) -> Result<
    (
        ironleaf_host::session_custody::SessionCustody,
        Result<(), LaunchError>,
    ),
    LaunchError,
> {
    let (connection, result) = quiesce_connection(
        connection,
        whole_deadline,
        shutdown_frame,
        result,
        stop,
        cancellation,
    )
    .await;
    let custody = terminal_custody(connection, verified_uuid)?;
    Ok((custody, result))
}

/// Output drain and transport close preserve typed authority on every outcome.
/// A drained/closed connection is not a resident-release or checkpoint receipt.
pub(crate) async fn quiesce_connection<T, A>(
    mut connection: ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    whole_deadline: Instant,
    shutdown_frame: &[u8],
    mut result: Result<(), LaunchError>,
    stop: Option<&Cancellation>,
    cancellation: &Cancellation,
) -> (
    ironleaf_host::diagnostic_connection::BoundedConnection<T, A>,
    Result<(), LaunchError>,
)
where
    T: ironleaf_java::driver::BoundedTransport,
    A: ironleaf_host::session_authority::SessionAuthority,
{
    if stop.is_some_and(Cancellation::is_cancelled) && !connection.observation().play_started {
        connection.close();
        cancellation.cancel();
        return (connection, result);
    }
    // At most one second inside the existing three-second terminal window;
    // no reads/ticks/new control requests, and no fabricated final packet.
    let drain_deadline = (Instant::now() + std::time::Duration::from_secs(1))
        .min(whole_deadline - std::time::Duration::from_secs(2));
    let mut output_drained = false;
    if !connection.is_closed() {
        for _ in 0..MAXIMUM_POLLS {
            if Instant::now() >= drain_deadline {
                break;
            }
            match connection.poll_quiesce() {
                Ok(DiagnosticProgress::Quiesced) => {
                    output_drained = true;
                    break;
                }
                Ok(DiagnosticProgress::Closed) => break,
                Ok(_) => {
                    tokio::time::sleep(
                        PAUSE.min(drain_deadline.saturating_duration_since(Instant::now())),
                    )
                    .await
                }
                Err(_) => break,
            }
        }
    }
    if result.is_ok() && !output_drained {
        result = Err(LaunchError::Runtime(
            "terminal retained output drain unconfirmed",
        ));
    }
    let mut final_frame_drained = false;
    if output_drained && !connection.is_closed() {
        for _ in 0..MAXIMUM_POLLS {
            if Instant::now() >= drain_deadline {
                break;
            }
            match connection.poll_shutdown_frame(shutdown_frame) {
                Ok(true) => {
                    final_frame_drained = true;
                    break;
                }
                Ok(false) => {
                    tokio::time::sleep(
                        PAUSE.min(drain_deadline.saturating_duration_since(Instant::now())),
                    )
                    .await
                }
                Err(_) => break,
            }
        }
    }
    if result.is_ok() && !final_frame_drained {
        result = Err(LaunchError::Runtime(
            "final disconnect frame drain unconfirmed",
        ));
    }
    // Actual output count is not peer receipt, world save or worker cleanup.
    connection.close();
    cancellation.cancel();
    (connection, result)
}

fn terminal_custody<T: ironleaf_java::driver::BoundedTransport>(
    connection: ironleaf_host::diagnostic_connection::BoundedConnection<T>,
    identity: [u8; 16],
) -> Result<ironleaf_host::session_custody::SessionCustody, LaunchError> {
    match connection.close_into_session_parts() {
        Ok(parts) => {
            Ok(ironleaf_host::session_custody::SessionCustody::from_motion_parts(parts, identity))
        }
        Err(failure) => Err(LaunchError::SessionRetirement(Box::new(failure))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_host::diagnostic_connection::BoundedConnection;
    use ironleaf_java::driver::{
        BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult,
    };
    use std::{
        cell::Cell,
        future::Future,
        pin::pin,
        rc::Rc,
        task::{Context, Poll, Waker},
    };
    struct Mock(Rc<Cell<usize>>);
    impl Drop for Mock {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    impl CandidateTransport for Mock {
        fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
            Err(TransportFault)
        }
        fn write(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
            Err(TransportFault)
        }
    }
    impl BoundedTransport for Mock {
        fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
            Err(TransportFault)
        }
        fn write_shutdown(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
            Err(TransportFault)
        }
        fn begin_play(&mut self) -> Result<(), TransportFault> {
            Err(TransportFault)
        }
        fn before_action(&mut self) -> Result<(), TransportFault> {
            Err(TransportFault)
        }
    }
    #[test]
    fn development_stop_in_configuration_closes_without_io_and_preserves_prior_refusal()
    -> Result<(), String> {
        for prior in [Ok(()), Err(LaunchError::Runtime("prior protocol refusal"))] {
            let (configuration, bootstrap) = crate::assembly::assemble()?;
            let snapshot = bootstrap
                .gameplay()
                .host()
                .editor()
                .prepare_checkpoint()
                .map_err(|e| format!("{e:?}"))?;
            let drops = Rc::new(Cell::new(0));
            let deadline = Instant::now() + Duration::from_secs(30);
            let connection = BoundedConnection::new_bounded(
                Mock(drops.clone()),
                configuration,
                bootstrap,
                deadline,
            )
            .map_err(|e| format!("{e:?}"))?;
            let stop = Cancellation::new();
            stop.cancel();
            let native_cancel = Cancellation::new();
            let expected = if prior.is_ok() {
                None
            } else {
                Some("prior protocol refusal")
            };
            // The immediate stop path can be polled directly without a Tokio
            // runtime, timer, socket, thread or native implementation.
            let mut future = pin!(finish_connection(
                connection,
                deadline,
                &[],
                prior,
                Some(&stop),
                &native_cancel,
                [1; 16],
            ));
            let Poll::Ready(result) = future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            else {
                return Err("configuration stop waited instead of closing".into());
            };
            let (editor, result) = result.map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                result,
                expected.map_or(Ok(()), |message| Err(LaunchError::Runtime(message)))
            );
            assert_eq!(
                editor
                    .editor()
                    .prepare_checkpoint()
                    .map_err(|e| format!("{e:?}"))?,
                snapshot
            );
            assert!(native_cancel.is_cancelled());
            assert_eq!(drops.get(), 1);
        }
        Ok(())
    }
}
