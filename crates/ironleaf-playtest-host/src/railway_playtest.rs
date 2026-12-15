//! Headless original one-attempt worker for the existing Railway TCP route.
//! The image entrypoint starts workers sequentially, with an external timeout.
//! The default is disposable. Explicit persistence retains the same coherent
//! world/player/cursor record across independently authenticated attempts.
use crate::{
    assembly,
    config::FinitePolicy,
    railway_config::{self, RailwayConfig},
    railway_status::{self, InitialKind, StatusExchange},
    session_loop::{self, SessionInput},
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_native_offline_candidate::{KeyMode, NativeLogin};
use std::{
    io::ErrorKind,
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};
#[derive(Debug)]
pub enum RailwayError {
    Setup(&'static str),
    Connection(&'static str),
    Session(crate::launch::LaunchError),
}

/// A confirmed save is a distinct supervised-process outcome. Ordinary status,
/// idle and refused-login exits must never advance the expected storage epoch.
pub enum RailwayOutcome {
    NoCheckpoint,
    CheckpointConfirmed {
        generation: u64,
        session_result: Result<(), crate::launch::LaunchError>,
    },
}

pub(crate) async fn initial_kind(
    stream: &TcpStream,
    deadline: Instant,
) -> Result<InitialKind, RailwayError> {
    stream
        .set_nonblocking(true)
        .map_err(|_| RailwayError::Connection("initial socket setup failed"))?;
    let mut bytes = [0; railway_status::INPUT_BYTES];
    for _ in 0..railway_status::MAX_POLLS {
        if Instant::now() >= deadline {
            return Err(RailwayError::Connection(
                "initial handshake deadline expired",
            ));
        }
        match stream.peek(&mut bytes) {
            Ok(0) => {
                return Err(RailwayError::Connection(
                    "initial peer closed before handshake",
                ));
            }
            Ok(n) => {
                if let Some(kind) =
                    railway_status::classify(&bytes[..n]).map_err(RailwayError::Connection)?
                {
                    return Ok(kind);
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(_) => return Err(RailwayError::Connection("initial socket peek failed")),
        }
        tokio::time::sleep(
            railway_status::PAUSE.min(deadline.saturating_duration_since(Instant::now())),
        )
        .await;
    }
    Err(RailwayError::Connection(
        "initial handshake poll budget exhausted",
    ))
}

pub(crate) async fn serve_status(
    mut stream: TcpStream,
    deadline: Instant,
) -> Result<(), RailwayError> {
    let mut exchange = StatusExchange::new().map_err(RailwayError::Connection)?;
    for _ in 0..railway_status::MAX_POLLS {
        if Instant::now() >= deadline {
            return Err(RailwayError::Connection("status deadline expired"));
        }
        if exchange
            .poll(&mut stream)
            .map_err(RailwayError::Connection)?
        {
            println!(
                "Original Railway status request completed; no login/authentication attempted."
            );
            return Ok(());
        }
        tokio::time::sleep(
            railway_status::PAUSE.min(deadline.saturating_duration_since(Instant::now())),
        )
        .await;
    }
    Err(RailwayError::Connection("status poll budget exhausted"))
}
enum RegionPersistenceHandle {
    Sync(ironleaf_storage::host::region::RegionStore),
    Async(ironleaf_storage::host::async_region::AsyncRegionWriter),
}

impl RegionPersistenceHandle {
    fn next_generation(&self) -> Result<u64, RailwayError> {
        match self {
            Self::Sync(store) => store
                .next_generation()
                .map_err(|_| RailwayError::Setup("region save next generation failed")),
            Self::Async(writer) => writer
                .next_generation()
                .map_err(|_| RailwayError::Setup("region save next generation failed")),
        }
    }

    fn commit_checkpoint(
        self,
        checkpoint: ironleaf_storage::region_checkpoint::RegionCheckpointV1,
    ) -> Result<u64, RailwayError> {
        match self {
            Self::Sync(mut store) => store
                .commit(&checkpoint)
                .map_err(|_| RailwayError::Setup("region checkpoint commit failed")),
            Self::Async(writer) => {
                writer
                    .enqueue(checkpoint)
                    .map_err(|_| RailwayError::Setup("region checkpoint enqueue failed"))?;
                writer
                    .shutdown()
                    .map_err(|_| RailwayError::Setup("region checkpoint flush failed"))
            }
        }
    }
}

fn peek_login_uuid(bytes: &[u8]) -> Option<[u8; 16]> {
    let limits = ironleaf_wire::frame::FrameLimits {
        maximum_body_bytes: 1024,
        maximum_length_prefix_bytes: 3,
    };
    let handshake = ironleaf_wire::frame::decode_uncompressed(bytes, limits).ok()??;
    let rest = bytes.get(handshake.consumed..)?;
    let login_start = ironleaf_wire::frame::decode_uncompressed(rest, limits).ok()??;
    if login_start.id != 0 {
        return None;
    }
    let mut reader = ironleaf_wire::primitive::Reader::new(login_start.payload);
    let _username = reader
        .string_utf8(ironleaf_wire::primitive::StringLimits {
            maximum_bytes: 64,
            maximum_utf16_units: 16,
        })
        .ok()?;
    let uuid_slice = reader.take(16, 16).ok()?;
    let mut uuid = [0u8; 16];
    uuid.copy_from_slice(uuid_slice);
    Some(uuid)
}

fn select_login_membership<'a>(
    stream: &TcpStream,
    config: &'a RailwayConfig,
) -> &'a ironleaf_host::uuid_allowlist::UuidAllowlist {
    if config.multi_membership().len() <= 1 {
        return config.membership();
    }
    let mut buf = [0u8; railway_status::INPUT_BYTES];
    let Ok(n) = stream.peek(&mut buf) else {
        return config.membership();
    };
    if let Some(uuid) = peek_login_uuid(&buf[..n])
        && let Some(allowlist) = config.multi_membership().allowlist_for(&uuid)
    {
        return allowlist;
    }
    config.membership()
}

pub fn run(
    config: RailwayConfig,
    persistence: &crate::session_lifecycle::SessionPersistence,
) -> Result<RailwayOutcome, RailwayError> {
    if config.normal_region_preview() && persistence.epoch().is_some() {
        return Err(RailwayError::Setup(
            "Normal region preview requires in-memory mode",
        ));
    }
    if config.overworld_streaming() && persistence.epoch().is_some() {
        return Err(RailwayError::Setup(
            "Overworld streaming requires in-memory mode",
        ));
    }
    if config.overworld_multiplayer() && persistence.epoch().is_some() {
        return Err(RailwayError::Setup(
            "Overworld multiplayer requires in-memory mode",
        ));
    }
    if config.overworld_multiplayer() {
        return crate::multiplayer_server::run(config, persistence);
    }
    if config.normal_surface_preview() && persistence.epoch().is_some() {
        return Err(RailwayError::Setup(
            "Normal surface preview requires in-memory mode",
        ));
    }
    let supports_region_save = config.normal_region_preview()
        || config.overworld_streaming()
        || config.overworld_multiplayer();
    if config.region_save_dir().is_some()
        && (!supports_region_save || persistence.epoch().is_some())
    {
        return Err(RailwayError::Setup(
            "Region save directory requires normal-region-preview, overworld-streaming, or overworld-multiplayer in-memory mode",
        ));
    }
    persistence
        .require_writable_epoch()
        .map_err(|_| RailwayError::Setup("persistent epoch exhausted; writable session refused"))?;
    let (region_store, saved_region) = match config.region_save_dir() {
        Some(save_dir) => {
            let (handle, saved) = if config.overworld_multiplayer() {
                let (writer, saved) =
                    ironleaf_storage::host::async_region::AsyncRegionWriter::open_or_init(save_dir)
                        .map_err(|_| RailwayError::Setup("region store initialization failed"))?;
                (RegionPersistenceHandle::Async(writer), saved)
            } else {
                let (store, saved) =
                    ironleaf_storage::host::region::RegionStore::open_or_init(save_dir)
                        .map_err(|_| RailwayError::Setup("region store initialization failed"))?;
                (RegionPersistenceHandle::Sync(store), saved)
            };
            if let Some(ref checkpoint) = saved
                && !config.allows_uuid(&checkpoint.player_uuid)
            {
                return Err(RailwayError::Setup(
                    "region checkpoint player UUID disagrees with allowlist",
                ));
            }
            (Some(handle), saved)
        }
        None => (None, None),
    };
    let process_started = Instant::now();
    let policy = config.session_policy();
    let (configuration, bootstrap) = if config.overworld_streaming()
        || config.overworld_multiplayer()
    {
        match saved_region.as_ref() {
            Some(checkpoint) => assembly::assemble_overworld_streaming_from_checkpoint(
                checkpoint,
                policy,
                config.yard_policy(),
            )
            .map_err(|_| RailwayError::Setup("Overworld streaming checkpoint assembly failed"))?,
            None => assembly::assemble_overworld_streaming(policy, config.yard_policy())
                .map_err(|_| RailwayError::Setup("Overworld streaming assembly failed"))?,
        }
    } else if config.normal_region_preview() {
        match saved_region.as_ref() {
            Some(checkpoint) => assembly::assemble_normal_region_from_checkpoint(
                checkpoint,
                policy,
                config.yard_policy(),
            )
            .map_err(|_| RailwayError::Setup("Normal region checkpoint assembly failed"))?,
            None => assembly::assemble_normal_region_preview(policy, config.yard_policy())
                .map_err(|_| RailwayError::Setup("Normal region preview assembly failed"))?,
        }
    } else if config.normal_surface_preview() {
        assembly::assemble_normal_surface_preview(policy, config.yard_policy())
            .map_err(|_| RailwayError::Setup("Normal surface preview assembly failed"))?
    } else {
        assembly::assemble_gameplay(policy, config.gameplay())
            .map_err(|_| RailwayError::Setup("configured in-memory assembly failed"))?
    };
    let configuration = configuration
        .with_compression_threshold(256)
        .map_err(|_| RailwayError::Setup("compression configuration failed"))?;
    let store =
        crate::session_custody::optional_from_configuration(persistence).map_err(|error| {
            RailwayError::Session(crate::launch::LaunchError::SessionStore(Box::new(error)))
        })?;
    let (store, reservation) = crate::session_custody::prepare_optional_bootstrap_reservation(
        store, &bootstrap,
    )
    .map_err(|error| {
        RailwayError::Session(crate::launch::LaunchError::SessionStore(Box::new(error)))
    })?;
    let maximum_bootstrap_bytes = reservation.as_ref().unwrap_or(&bootstrap).staged_bytes();
    if Instant::now() >= process_started + railway_config::STARTUP_LIMIT {
        return Err(RailwayError::Setup("startup deadline expired"));
    }
    // First native demand in this fresh worker, before any HTTP client/runtime.
    let login = NativeLogin::new_with_policy(KeyMode::LegacyLogin1024, policy)
        .map_err(|_| RailwayError::Setup("native initialization refused"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| RailwayError::Setup("runtime initialization failed"))?;
    let mut session_deadline = None;
    let result=runtime.block_on(async {
        let idle_deadline=railway_config::accept_deadline_for_policy(policy, process_started, Instant::now()).ok_or(RailwayError::Setup("startup deadline expired"))?;
        let listener=TcpListener::bind(config.bind()).map_err(|_|RailwayError::Setup("TCP25565 bind failed"))?;
        listener.set_nonblocking(true).map_err(|_|RailwayError::Setup("nonblocking listener failed"))?;
        println!("Original Ironleaf Railway worker listening on TCP25565; explicit session policy, online authentication, one attempt.");
        for _ in 0..12_000 {
            if Instant::now()>=idle_deadline { return Ok(None); }
            match listener.accept() {
                Ok((stream,_peer))=>{
                    let _ = stream.set_nodelay(true);
                    drop(listener);
                    let started=Instant::now();
                    if started>=idle_deadline { return Ok(None); }
                    let auth_deadline=started+FinitePolicy::FIXED.auth_limit;
                    let whole_deadline=started+Duration::from_secs(policy.whole_seconds());
                    session_deadline=Some(whole_deadline);
                    match initial_kind(&stream,auth_deadline).await? {
                        InitialKind::Status=>{
                            println!("Original Railway connection classified: status (not login).");
                            serve_status(stream,started+railway_status::STATUS_LIMIT).await?;
                            return Ok(None);
                        },
                        InitialKind::Login=>println!("Original Railway connection classified: login; original authentication deadline retained."),
                    }
                    let plan=assembly::session_plan(auth_deadline,whole_deadline,&configuration,reservation.as_ref().unwrap_or(&bootstrap)).map_err(|_|RailwayError::Setup("finite reservations refused"))?;
                    let membership = select_login_membership(&stream, &config);
                    let stop=Cancellation::new(); // no stdin/EOF cancellation in headless mode
                    return session_loop::run(SessionInput {stream,login,plan,configuration,bootstrap,membership,started,auth_deadline,whole_deadline,
                        resumed:store.as_ref().and_then(|store|store.resumed()),maximum_bootstrap_bytes},Some(&stop)).await.map(Some).map_err(RailwayError::Session);
                },
                Err(e) if e.kind()==ErrorKind::WouldBlock=>{},
                Err(_)=>return Err(RailwayError::Setup("listener accept failed")),
            }
            tokio::time::sleep(Duration::from_millis(10).min(idle_deadline.saturating_duration_since(Instant::now()))).await;
        }
        Ok(None)
    });
    drop(runtime); // external process timeout also bounds residual teardown
    let terminal = match result {
        Ok(terminal) => terminal,
        Err(RailwayError::Session(crate::launch::LaunchError::ClosedNative(slot)))
            if region_store.is_some() =>
        {
            let Some(region_store) = region_store else {
                return Err(RailwayError::Setup("region store missing after session"));
            };
            let Some(closed) = slot.into_inner() else {
                return Err(RailwayError::Setup("closed region custody slot empty"));
            };
            match closed.into_region_checkpoint_parts() {
                Ok(extracted) => {
                    let generation = region_store.next_generation()?;
                    let checkpoint = assembly::capture_region_checkpoint(
                        generation,
                        extracted.player_uuid,
                        &extracted.parts,
                        extracted.selected_slot,
                        extracted.rotation,
                        extracted.wear_totals,
                    )
                    .map_err(|_| RailwayError::Setup("region checkpoint capture failed"))?;
                    let committed = region_store.commit_checkpoint(checkpoint)?;
                    eprintln!("Private Plains region checkpoint committed generation={committed}");
                    if let Some(session_err) = extracted.session_error {
                        return Err(RailwayError::Session(session_err));
                    }
                    return Ok(RailwayOutcome::NoCheckpoint);
                }
                Err(crate::session_pipeline::RegionCheckpointExtractError::Unsupported(closed)) => {
                    let slot = crate::session_pipeline::NativeCustodyReservation::reserve()
                        .retain(*closed);
                    return Err(RailwayError::Session(
                        crate::launch::LaunchError::ClosedNative(slot),
                    ));
                }
                Err(crate::session_pipeline::RegionCheckpointExtractError::Retirement(
                    _failure,
                )) => {
                    return Err(RailwayError::Setup("region session retirement failed"));
                }
            }
        }
        Err(error) => {
            if let RailwayError::Session(ref inner) = error
                && let Some(mut store) = store
            {
                inner.retain_failed_session_fence(&mut store);
            }
            return Err(error);
        }
    };
    if let Some((custody, session_result)) = terminal {
        let Some(store) = store else {
            eprintln!(
                "Private session retained at library boundary; default Railway has no persistent root. Reconnect persistence unsupported; process exit discards memory."
            );
            return Err(RailwayError::Session(
                crate::launch::LaunchError::SessionRetained(Box::new(custody)),
            ));
        };
        let deadline =
            session_deadline.ok_or(RailwayError::Setup("original session deadline missing"))?;
        let saved = store.checkpoint(custody, deadline).map_err(|error| {
            RailwayError::Session(crate::launch::LaunchError::SessionStore(Box::new(error)))
        })?;
        eprintln!(
            "Private world/player session checkpoint confirmed generation={}",
            saved.generation
        );
        let generation = saved.generation;
        drop(saved);
        return Ok(RailwayOutcome::CheckpointConfirmed {
            generation,
            session_result,
        });
    }
    Ok(RailwayOutcome::NoCheckpoint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_wire::{
        frame::{self, FrameLimits},
        primitive::encode_varint,
    };
    use std::io::{Read, Write};

    #[test]
    fn terminal_epoch_cannot_start_a_mutation_capable_session() -> Result<(), String> {
        let persistence = crate::session_lifecycle::SessionPersistence::from_pair(
            Some(
                std::env::temp_dir()
                    .join("ironleaf-terminal-epoch-never-opened")
                    .into_os_string(),
            ),
            Some(u64::MAX.to_string().into()),
        )
        .map_err(|_| "terminal epoch fixture configuration")?;
        let config = RailwayConfig::new("01010101-0101-0101-0101-010101010101")
            .map_err(|_| "membership fixture configuration")?;
        assert!(matches!(
            run(config, &persistence),
            Err(RailwayError::Setup(
                "persistent epoch exhausted; writable session refused"
            ))
        ));
        Ok(())
    }

    fn pair() -> Result<(TcpStream, TcpStream), String> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
        let client = TcpStream::connect(listener.local_addr().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let (server, _) = listener.accept().map_err(|e| e.to_string())?;
        server.set_nonblocking(true).map_err(|e| e.to_string())?;
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .map_err(|e| e.to_string())?;
        Ok((server, client))
    }
    fn frame(id: i32, payload: &[u8]) -> Result<Vec<u8>, String> {
        frame::encode_uncompressed(
            id,
            payload,
            FrameLimits {
                maximum_body_bytes: 1024,
                maximum_length_prefix_bytes: 3,
            },
        )
        .map_err(|e| format!("{e:?}"))
    }
    fn handshake(next: u8) -> Result<Vec<u8>, String> {
        let (number, n) = encode_varint(777);
        let mut body = number[..n].to_vec();
        body.extend_from_slice(&[1, b'x', 0x63, 0xdd, next]);
        frame(0, &body)
    }
    fn runtime() -> Result<tokio::runtime::Runtime, String> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
    }
    #[test]
    fn login_peek_preserves_entire_same_socket_handshake_hello_and_tail() -> Result<(), String> {
        let (mut server, mut client) = pair()?;
        let mut input = handshake(2)?;
        input.extend(frame(
            0,
            &[1, b'x', 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
        )?);
        input.extend_from_slice(&[0xaa, 0xbb, 0xcc]);
        client.write_all(&input).map_err(|e| e.to_string())?;
        let kind = runtime()?
            .block_on(initial_kind(
                &server,
                Instant::now() + Duration::from_secs(1),
            ))
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(kind, InitialKind::Login);
        let mut retained = vec![0; input.len()];
        server
            .read_exact(&mut retained)
            .map_err(|e| e.to_string())?;
        assert_eq!(retained, input);
        Ok(())
    }
    #[test]
    fn status_round_trip_and_expired_initial_deadline_without_native_or_http() -> Result<(), String>
    {
        let (server, mut client) = pair()?;
        let mut input = handshake(1)?;
        input.extend(frame(0, &[])?);
        let token = 12345_i64.to_be_bytes();
        input.extend(frame(1, &token)?);
        client.write_all(&input).map_err(|e| e.to_string())?;
        let runtime = runtime()?;
        assert!(matches!(
            runtime.block_on(initial_kind(&server, Instant::now())),
            Err(RailwayError::Connection(
                "initial handshake deadline expired"
            ))
        ));
        assert_eq!(
            runtime
                .block_on(initial_kind(
                    &server,
                    Instant::now() + Duration::from_secs(1)
                ))
                .map_err(|e| format!("{e:?}"))?,
            InitialKind::Status
        );
        runtime
            .block_on(serve_status(
                server,
                Instant::now() + Duration::from_secs(1),
            ))
            .map_err(|e| format!("{e:?}"))?;
        let mut output = Vec::new();
        client.read_to_end(&mut output).map_err(|e| e.to_string())?;
        assert!(
            output
                .windows(b"Original Ironleaf".len())
                .any(|s| s == b"Original Ironleaf")
        );
        assert!(output.ends_with(&frame(1, &token)?));
        Ok(())
    }

    #[test]
    fn region_save_dir_refuses_corrupt_store_protected_path_and_uuid_mismatch() -> Result<(), String>
    {
        let base = std::env::temp_dir().join(format!(
            "ironleaf-railway-region-failclosed-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
        std::fs::write(base.join("region.ilrg"), b"corrupt").map_err(|e| e.to_string())?;

        let persistence = crate::session_lifecycle::SessionPersistence::Disabled;
        let corrupt_config = RailwayConfig::new("01010101-0101-0101-0101-010101010101")
            .map_err(|_| "membership fixture")?
            .with_normal_region_preview()
            .with_region_save_dir(Some(base.clone()));
        assert!(matches!(
            run(corrupt_config, &persistence),
            Err(RailwayError::Setup("region store initialization failed"))
        ));

        let protected = if cfg!(windows) {
            std::path::PathBuf::from(r"C:\pumpkin\region-save")
        } else {
            std::path::PathBuf::from("/pumpkin/region-save")
        };
        let protected_config = RailwayConfig::new("01010101-0101-0101-0101-010101010101")
            .map_err(|_| "membership fixture")?
            .with_normal_region_preview()
            .with_region_save_dir(Some(protected));
        assert!(matches!(
            run(protected_config, &persistence),
            Err(RailwayError::Setup("region store initialization failed"))
        ));

        let mismatched_dir = base.join("mismatched");
        std::fs::create_dir_all(&mismatched_dir).map_err(|e| e.to_string())?;
        let (_, bootstrap) = assembly::assemble_normal_region_preview(
            ironleaf_session_policy::SessionPolicy::Alpha30,
            crate::yard_policy::YardPolicy::Material64,
        )?;
        let selected = bootstrap.gameplay().selected_slot();
        let rotation = bootstrap.gameplay().rotation();
        let wear = bootstrap
            .gameplay()
            .host()
            .resource_wear_totals()
            .ok_or("wear totals")?;
        let parts = bootstrap
            .into_session_parts()
            .map_err(|e| format!("{e:?}"))?;
        let checkpoint =
            assembly::capture_region_checkpoint(1, [0x22; 16], &parts, selected, rotation, wear)?;
        {
            let (mut store, loaded) =
                ironleaf_storage::host::region::RegionStore::open_or_init(&mismatched_dir)
                    .map_err(|e| format!("{e:?}"))?;
            assert!(loaded.is_none());
            store.commit(&checkpoint).map_err(|e| format!("{e:?}"))?;
        }
        let wrong_uuid_config = RailwayConfig::new("01010101-0101-0101-0101-010101010101")
            .map_err(|_| "membership fixture")?
            .with_normal_region_preview()
            .with_region_save_dir(Some(mismatched_dir));
        assert!(matches!(
            run(wrong_uuid_config, &persistence),
            Err(RailwayError::Setup(
                "region checkpoint player UUID disagrees with allowlist"
            ))
        ));

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }

    #[test]
    fn multi_uuid_login_peek_selects_matching_allowlist_without_consuming_bytes()
    -> Result<(), String> {
        let (server, mut client) = pair()?;
        let u1 = "01010101-0101-0101-0101-010101010101";
        let u2 = "02020202-0202-0202-0202-020202020202";
        let config = RailwayConfig::from_uuid_sources(Some(u1), Some(u2))
            .map_err(|_| "valid multi uuid config")?;

        let mut input = handshake(2)?;
        input.extend(frame(
            0,
            &[1, b'p', 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2],
        )?);
        assert_eq!(peek_login_uuid(&input), Some([2; 16]));
        client.write_all(&input).map_err(|e| e.to_string())?;

        let mut server = server;
        server.set_nonblocking(false).map_err(|e| e.to_string())?;
        let selected = select_login_membership(&server, &config);
        assert!(selected.contains(&[2; 16]));
        assert!(!selected.contains(&[1; 16]));

        let mut drained = vec![0u8; input.len()];
        server.read_exact(&mut drained).map_err(|e| e.to_string())?;
        assert_eq!(drained, input);
        Ok(())
    }
}
