//! Ordinary source orchestration behind the guarded qualification permit. The
//! live inner-supervisor lease spans this function. The separately owned outer
//! controller must retain container cleanup and host capacity custody through
//! native work, residual HTTP teardown, runtime drop and final worker cleanup.
//! The first slice is ephemeral; no checkpoint or restart recovery is claimed.
#![cfg(feature = "native-http")]
use crate::{
    assembly,
    config::Config,
    launch::{LaunchError, LaunchPermit},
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
/// Guarded source path only. The caller retains the live permit across this
/// function; all effects remain downstream of that same gate.
pub(crate) fn serve_once(config: Config, _permit: &LaunchPermit) -> Result<(), LaunchError> {
    if config.membership().is_empty() {
        return Err(LaunchError::Runtime(
            "private membership configuration missing",
        ));
    }
    let started = Instant::now();
    let auth_deadline = started + config.policy().auth_limit;
    let whole_deadline = started + config.policy().whole_limit;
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
        let stream = accept_once(&listener, auth_deadline).await?;
        drop(listener); // One accepted physical connection; no future accepts.
        crate::session_loop::run(
            crate::session_loop::SessionInput {
                stream,
                login,
                plan,
                configuration,
                bootstrap,
                membership: config.membership(),
                started,
                auth_deadline,
                whole_deadline,
            },
            None,
        )
        .await
    });
    // This is ordinary runtime teardown, never a cleanup receipt. The permit
    // reference remains borrowed through teardown; outer domain cleanup and
    // host-global capacity release remain separately owned and unqualified.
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
