//! Headless original one-attempt worker for the existing Railway TCP route.
//! The image entrypoint starts workers sequentially, with an external timeout.
//! No console reader, protected permit, filesystem world or persistent state.
use crate::{
    assembly,
    config::FinitePolicy,
    railway_config::{self, RailwayConfig},
    session_loop::{self, SessionInput},
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_native_offline_candidate::{KeyMode, NativeLogin};
use std::{
    io::ErrorKind,
    net::TcpListener,
    time::{Duration, Instant},
};
#[derive(Debug)]
pub enum RailwayError {
    Setup(&'static str),
    Session(crate::launch::LaunchError),
}
pub fn run(config: RailwayConfig) -> Result<(), RailwayError> {
    let process_started = Instant::now();
    let (configuration, bootstrap) =
        assembly::assemble().map_err(|_| RailwayError::Setup("fixed in-memory assembly failed"))?;
    if Instant::now() >= process_started + railway_config::STARTUP_LIMIT {
        return Err(RailwayError::Setup("startup deadline expired"));
    }
    // First native demand in this fresh worker, before any HTTP client/runtime.
    let login = NativeLogin::new(KeyMode::LegacyLogin1024)
        .map_err(|_| RailwayError::Setup("native initialization refused"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| RailwayError::Setup("runtime initialization failed"))?;
    let result=runtime.block_on(async {
        let idle_deadline=railway_config::accept_deadline(process_started,Instant::now()).ok_or(RailwayError::Setup("startup deadline expired"))?;
        let listener=TcpListener::bind(config.bind()).map_err(|_|RailwayError::Setup("TCP25565 bind failed"))?;
        listener.set_nonblocking(true).map_err(|_|RailwayError::Setup("nonblocking listener failed"))?;
        println!("Original Ironleaf Railway worker listening on TCP25565; disposable world, online authentication, one attempt.");
        for _ in 0..1200 {
            if Instant::now()>=idle_deadline { return Ok(None); }
            match listener.accept() {
                Ok((stream,_peer))=>{
                    drop(listener);
                    let started=Instant::now();
                    if started>=idle_deadline { return Ok(None); }
                    let auth_deadline=started+FinitePolicy::FIXED.auth_limit;
                    let whole_deadline=started+FinitePolicy::FIXED.whole_limit;
                    let plan=assembly::session_plan(auth_deadline,whole_deadline,&configuration,&bootstrap).map_err(|_|RailwayError::Setup("finite reservations refused"))?;
                    let stop=Cancellation::new(); // no stdin/EOF cancellation in headless mode
                    return session_loop::run(SessionInput {stream,login,plan,configuration,bootstrap,membership:config.membership(),started,auth_deadline,whole_deadline},Some(&stop)).await.map(Some).map_err(RailwayError::Session);
                },
                Err(e) if e.kind()==ErrorKind::WouldBlock=>{},
                Err(_)=>return Err(RailwayError::Setup("listener accept failed")),
            }
            tokio::time::sleep(Duration::from_millis(100).min(idle_deadline.saturating_duration_since(Instant::now()))).await;
        }
        Ok(None)
    });
    drop(runtime); // external process timeout also bounds residual teardown
    if let Some((editor, session_result)) = result? {
        drop(editor); // no HostStore/checkpoint or /pumpkin access
        session_result.map_err(RailwayError::Session)?;
    }
    Ok(())
}
