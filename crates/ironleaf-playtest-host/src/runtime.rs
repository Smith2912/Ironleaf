//! Ordinary source orchestration behind the uninhabited qualification permit.
//! No supervisor or cleanup capability is implemented here. A future reviewed
//! permit producer must retain externally owned worker/capacity custody through
//! native work, residual HTTP teardown, runtime drop and final worker cleanup.
//! The first slice is ephemeral; no checkpoint or restart recovery is claimed.
#![cfg(feature = "native-http")]
use crate::{
    assembly,
    config::Config,
    handshake_pump::{HandshakePump, Progress as HandshakeProgress},
    launch::{LaunchError, LaunchPermit},
    session_pipeline,
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::{HelloStep, ListenerSessionOwner, PendingSocketLogin};
use ironleaf_host::{
    candidate_bootstrap::BootstrapError,
    diagnostic_connection::{DiagnosticError, DiagnosticProgress},
    tick_scheduler::{TickDecision, TickScheduler},
};
use ironleaf_native_offline_candidate::{KeyMode, NativeLogin};
use std::{
    io::ErrorKind,
    net::{TcpListener, TcpStream},
    path::Path,
    time::{Duration, Instant},
};

const MAXIMUM_POLLS: usize = 4096;
const PAUSE: Duration = Duration::from_millis(10);
fn ensure_fresh_root(config: &Config) -> Result<(), LaunchError> {
    let root = config.fresh_world();
    let parent = root
        .parent()
        .ok_or(LaunchError::Runtime("fresh root has no parent"))?;
    if parent != Path::new("/var/lib/ironleaf-playtest") {
        return Err(LaunchError::Runtime("fresh root parent rejected"));
    }
    let metadata = std::fs::symlink_metadata(parent)
        .map_err(|_| LaunchError::Runtime("owned root parent unavailable"))?;
    if !metadata.file_type().is_dir()
        || metadata.file_type().is_symlink()
        || std::fs::canonicalize(parent)
            .map_err(|_| LaunchError::Runtime("root parent cannot be resolved"))?
            != parent
    {
        return Err(LaunchError::Runtime(
            "root parent must be its literal nonsymlink directory",
        ));
    }
    // create_dir is exclusive for this final component: existing roots, files,
    // symlinks and stale run IDs all fail. Never create ancestors or delete roots.
    // Inspect the existing empty parent and every ancestor before any mutation.
    // Postcreation validation remains necessary; no race-proof reservation is
    // claimed, and failures never trigger automatic directory cleanup/reuse.
    ironleaf_storage::fresh_root::validate_fresh_root(parent, &[Path::new("/pumpkin")])
        .map_err(|_| LaunchError::Runtime("fresh root parent validation rejected"))?;
    std::fs::create_dir(root)
        .map_err(|_| LaunchError::Runtime("fresh root already exists or cannot be created"))?;
    ironleaf_storage::fresh_root::validate_fresh_root(root, &[Path::new("/pumpkin")])
        .map_err(|_| LaunchError::Runtime("fresh root validation rejected"))?;
    Ok(())
}
fn fresh(deadline: Instant) -> Result<(), LaunchError> {
    if Instant::now() >= deadline {
        Err(LaunchError::Runtime("original deadline expired"))
    } else {
        Ok(())
    }
}
async fn accept_once(listener: &TcpListener, deadline: Instant) -> Result<TcpStream, LaunchError> {
    for _ in 0..MAXIMUM_POLLS {
        fresh(deadline)?;
        match listener.accept() {
            Ok((stream, _)) => {
                fresh(deadline)?;
                return Ok(stream);
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(_) => return Err(LaunchError::Runtime("listener accept failed")),
        }
        tokio::time::sleep(PAUSE).await;
    }
    Err(LaunchError::Runtime("accept poll budget exhausted"))
}
/// Source path only: the gate cannot currently construct this permit, and tests
/// never invoke this function. All effects are downstream of that same gate.
pub(crate) fn serve_once(config: Config, _permit: &LaunchPermit) -> Result<(), LaunchError> {
    if config.membership().is_empty() {
        return Err(LaunchError::Runtime(
            "private membership configuration missing",
        ));
    }
    let started = Instant::now();
    let auth_deadline = started + config.policy().auth_limit;
    let whole_deadline = started + config.policy().whole_limit;
    let play_deadline = whole_deadline - crate::config::TERMINAL_SAVE_RESERVE;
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

    fresh(auth_deadline)?;
    let (configuration, bootstrap, world_store, world_epoch) = match config.world_mode() {
        crate::config::WorldMode::Fresh => {
            let (configuration, bootstrap) = assembly::assemble()
                .map_err(|_| LaunchError::Runtime("fixed core assembly failed"))?;
            ensure_fresh_root(&config)?;
            let store =
                crate::world_session::open_fresh(config.fresh_world(), &[Path::new("/pumpkin")])
                    .map_err(|_| LaunchError::Runtime("fresh world writer acquisition rejected"))?;
            (configuration, bootstrap, store, None)
        }
        crate::config::WorldMode::Resume { epoch } => {
            let owner = crate::world_session::open_resume(
                config.fresh_world(),
                &[Path::new("/pumpkin")],
                crate::config::WORLD_NAMESPACE,
                epoch,
            )
            .map_err(|error| LaunchError::Resume(Box::new(error)))?;
            let (configuration, bootstrap, store, generation) =
                crate::world_session::stage_resume(owner)
                    .map_err(|error| LaunchError::ResumeStage(Box::new(error)))?;
            (configuration, bootstrap, store, Some(generation))
        }
    };
    let plan = assembly::session_plan(auth_deadline, whole_deadline, &configuration, &bootstrap)
        .map_err(|_| LaunchError::Runtime("finite stage reservations rejected"))?;
    fresh(auth_deadline)?;
    // Exactly one native key owner. External qualified supervision must already
    // exist; this function does not launch a worker or install a native backend.
    let login = NativeLogin::new(KeyMode::LegacyLogin1024)
        .map_err(|_| LaunchError::Runtime("native login initialization failed"))?;
    fresh(auth_deadline)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| LaunchError::Runtime("async runtime initialization failed"))?;
    fresh(auth_deadline)?;
    let result = runtime.block_on(async {
        let listener = TcpListener::bind(config.bind())
            .map_err(|_| LaunchError::Runtime("literal listener bind failed"))?;
        listener
            .set_nonblocking(true)
            .map_err(|_| LaunchError::Runtime("nonblocking listener setup failed"))?;
        let listener_session = ListenerSessionOwner::new();
        let stream = accept_once(&listener, auth_deadline).await?;
        drop(listener); // One accepted physical connection; no future accepts.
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
        let mut connection = session_pipeline::run_bounded(
            &mut owner,
            configuration,
            bootstrap,
            config.membership(),
        )
        .await
        .map_err(|_| LaunchError::Runtime("sealed bounded session transfer rejected"))?;
        let deadline_ns = u64::try_from(config.policy().whole_limit.as_nanos())
            .map_err(|_| LaunchError::Runtime("scheduler deadline overflow"))?;
        let mut scheduler = TickScheduler::new(0, deadline_ns, 50_000_000, 1)
            .map_err(|_| LaunchError::Runtime("finite scheduler rejected"))?;
        let mut result = async {
            for _ in 0..MAXIMUM_POLLS {
                if Instant::now() >= play_deadline {
                    return Ok(());
                }
                fresh(whole_deadline)?;
                match connection
                    .poll()
                    .map_err(|_| LaunchError::Runtime("bounded connection closed or exhausted"))?
                {
                    DiagnosticProgress::Closed | DiagnosticProgress::Quiesced => return Ok(()),
                    DiagnosticProgress::Pending
                    | DiagnosticProgress::Input
                    | DiagnosticProgress::Output => {}
                }
                let elapsed_ns = u64::try_from(started.elapsed().as_nanos())
                    .map_err(|_| LaunchError::Runtime("scheduler timestamp overflow"))?;
                let decision = scheduler
                    .poll(elapsed_ns)
                    .map_err(|_| LaunchError::Runtime("scheduler timestamp regressed"))?;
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
                        Err(_) => return Err(LaunchError::Runtime("bounded model tick rejected")),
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
            Err(LaunchError::Runtime("whole-session poll budget exhausted"))
        }
        .await;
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
                match connection.poll_shutdown_frame(&shutdown_frame) {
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
        let editor = connection
            .into_world_editor()
            .map_err(|_| LaunchError::Runtime("closed world handback rejected"))?;
        drop(owner);
        Ok((editor, result))
    });
    // This is ordinary runtime teardown, never a cleanup receipt. The permit
    // reference remains borrowed through teardown; actual outer worker cleanup
    // and capacity release are still unqualified and cannot currently be entered.
    drop(runtime);
    let (editor, session_result) = result?;
    // Close/runtime drop establish no durability or worker cleanup. Original
    // whole deadline still gates actual publication; failure retains world owner.
    let parts = crate::world_session::checkpoint_terminal(
        world_store,
        editor,
        crate::config::WORLD_NAMESPACE,
        world_epoch,
        whole_deadline,
    )
    .map_err(|blocked| LaunchError::World(Box::new(blocked)))?;
    drop(parts);
    session_result
}
