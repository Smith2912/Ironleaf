//! Fixed headless worker; the existing service's source entrypoint owns restart.
use ironleaf_playtest_host::{
    railway_config::{
        ALLOWED_UUID_ENV, ALLOWED_UUIDS_ENV, BUG_REPORT_URL_ENV, CHAT_AUTHORITY_ENV,
        OPERATOR_UUIDS_ENV, RECOVER_FALLEN_ENV, RailwayConfig, RailwayWorldMode,
        SESSION_POLICY_ENV, VERBOSE_DIAGNOSTICS_ENV, WORLD_MODE_ENV, WORLD_SEED_ENV,
        parse_world_seed, session_policy_from_option,
    },
    railway_playtest::{self, RailwayError, RailwayOutcome},
    session_lifecycle::{
        EPOCH_ENV, REGION_SAVE_DIR_ENV, ROOT_ENV, SessionPersistence, parse_region_save_dir,
    },
    yard_policy::{YARD_POLICY_ENV, YardPolicy},
};
use std::process::ExitCode;

// Print only controlled labels, counts and limits. Config validation does
// not read the world or establish that a deployment passed qualification.
fn startup_summary(config: &RailwayConfig, epoch: bool) -> String {
    let mode = config.world_mode().label();
    let policy = config.connection_policy();
    let connection = policy.whole_seconds();
    let listed = config.multi_membership().len();
    let region = config.region_save_dir().is_some();
    let storage = if region {
        "region"
    } else if epoch {
        "session"
    } else {
        "memory"
    };
    if config.overworld_multiplayer() {
        let [level0, level2, level4] = config.multiplayer_permission_counts();
        let safety = if region { "check_at_open" } else { "disabled" };
        return format!(
            "world_mode={mode} listener=persistent connection_limit_seconds={connection} allowlisted={listed} level0={level0} level2={level2} level4={level4} storage={storage} safety_copy={safety} promotion_qualification=external_required"
        );
    }
    let play = policy.play_seconds().unwrap_or_default();
    let selector = policy.label();
    let profile = config.yard_policy().label();
    format!(
        "world_mode={mode} listener=single_session session_policy={selector} play_limit_seconds={play} connection_limit_seconds={connection} allowlisted={listed} multiplayer_permissions=inactive storage={storage} safety_copy=disabled yard_profile={profile} promotion_qualification=not_applicable"
    )
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).take(2).collect();
    let checking = arguments == ["--check-config"];
    let advancing = arguments == ["--advance-session-epoch"];
    let preview = arguments == ["--serve-normal-surface-preview"];
    let region = arguments == ["--serve-normal-region-preview"];
    let streaming = arguments == ["--serve-overworld-streaming"];
    let multiplayer = arguments == ["--serve-overworld-multiplayer"];
    let serving_yard = arguments == ["--serve"];
    if !checking && !advancing && !preview && !region && !streaming && !multiplayer && !serving_yard
    {
        eprintln!(
            "Use --check-config, --advance-session-epoch, --serve, --serve-normal-surface-preview, --serve-normal-region-preview, --serve-overworld-streaming or --serve-overworld-multiplayer."
        );
        return ExitCode::from(64);
    }
    let Ok(persistence) =
        SessionPersistence::from_pair(std::env::var_os(ROOT_ENV), std::env::var_os(EPOCH_ENV))
    else {
        eprintln!("Explicit session persistence configuration refused");
        return ExitCode::from(78);
    };
    // Called by the source-owned parent only after exit code2 confirms an exact
    // next-generation durable checkpoint. Pure configuration: no storage probe,
    // native initialization, socket, session service or epoch guessing.
    if advancing {
        let Some(epoch) = persistence.epoch().and_then(|epoch| epoch.next().ok()) else {
            eprintln!("Session epoch advancement refused");
            return ExitCode::from(78);
        };
        println!("{epoch}");
        return ExitCode::SUCCESS;
    }
    if persistence.require_writable_epoch().is_err() {
        eprintln!("Persistent epoch exhausted; writable session startup refused");
        return ExitCode::from(78);
    }
    let single_uuid = match std::env::var(ALLOWED_UUID_ENV) {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            eprintln!("Eligible UUID configuration refused");
            return ExitCode::from(78);
        }
    };
    let multi_uuids = match std::env::var(ALLOWED_UUIDS_ENV) {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            eprintln!("Eligible UUID configuration refused");
            return ExitCode::from(78);
        }
    };
    if single_uuid.is_none() && multi_uuids.is_none() {
        eprintln!("One eligible UUID is required");
        return ExitCode::from(78);
    }
    let Ok(config) =
        RailwayConfig::from_uuid_sources(single_uuid.as_deref(), multi_uuids.as_deref())
    else {
        eprintln!("Eligible UUID configuration refused");
        return ExitCode::from(78);
    };
    // Trusted operator choices are finite and precede template construction.
    // Missing configuration preserves legacy8/railway60/yard; saved data never selects them.
    let Ok(yard_policy) = YardPolicy::from_option(std::env::var_os(YARD_POLICY_ENV).as_deref())
    else {
        eprintln!("Controlled yard profile configuration refused");
        return ExitCode::from(78);
    };
    let Ok(session_policy) =
        session_policy_from_option(std::env::var_os(SESSION_POLICY_ENV).as_deref())
    else {
        eprintln!("Explicit session policy configuration refused");
        return ExitCode::from(78);
    };
    let env_world_mode = std::env::var_os(WORLD_MODE_ENV);
    let Ok(parsed_world_mode) = RailwayWorldMode::from_option(env_world_mode.as_deref()) else {
        eprintln!("Explicit world mode configuration refused");
        return ExitCode::from(78);
    };
    let world_mode = if checking {
        parsed_world_mode
    } else if multiplayer {
        if env_world_mode.is_some() && parsed_world_mode != RailwayWorldMode::OverworldMultiplayer {
            eprintln!("World mode disagrees with --serve-overworld-multiplayer");
            return ExitCode::from(78);
        }
        RailwayWorldMode::OverworldMultiplayer
    } else if streaming {
        if env_world_mode.is_some() && parsed_world_mode != RailwayWorldMode::OverworldStreaming {
            eprintln!("World mode disagrees with --serve-overworld-streaming");
            return ExitCode::from(78);
        }
        RailwayWorldMode::OverworldStreaming
    } else if region {
        if env_world_mode.is_some() && parsed_world_mode != RailwayWorldMode::NormalRegionPreview {
            eprintln!("World mode disagrees with --serve-normal-region-preview");
            return ExitCode::from(78);
        }
        RailwayWorldMode::NormalRegionPreview
    } else if preview {
        if env_world_mode.is_some() && parsed_world_mode != RailwayWorldMode::NormalSurfacePreview {
            eprintln!("World mode disagrees with --serve-normal-surface-preview");
            return ExitCode::from(78);
        }
        RailwayWorldMode::NormalSurfacePreview
    } else {
        if env_world_mode.is_some() && parsed_world_mode != RailwayWorldMode::Yard {
            eprintln!("World mode disagrees with --serve");
            return ExitCode::from(78);
        }
        RailwayWorldMode::Yard
    };
    let config = if world_mode == RailwayWorldMode::OverworldMultiplayer
        && let Some(operators) = std::env::var_os(OPERATOR_UUIDS_ENV)
    {
        let Some(config) = operators
            .to_str()
            .and_then(|csv| config.with_operator_uuids_csv(csv).ok())
        else {
            eprintln!("Operator list must contain up to 128 allowlisted UUIDs");
            return ExitCode::from(78);
        };
        config
    } else {
        config
    };
    if std::env::var_os(VERBOSE_DIAGNOSTICS_ENV).is_some_and(|v| v != "0" && v != "1") {
        eprintln!("Invalid diagnostics flag");
        return ExitCode::from(78);
    }
    let config = if world_mode == RailwayWorldMode::OverworldMultiplayer {
        let Ok(config) =
            config.with_chat_authority(std::env::var_os(CHAT_AUTHORITY_ENV).as_deref())
        else {
            eprintln!("Invalid multiplayer chat authority");
            return ExitCode::from(78);
        };
        config
    } else {
        config
    };
    let Ok(region_save_dir) = parse_region_save_dir(std::env::var_os(REGION_SAVE_DIR_ENV)) else {
        eprintln!("Explicit region save directory configuration refused");
        return ExitCode::from(78);
    };
    let Ok(config) = config.with_bug_report_url(std::env::var_os(BUG_REPORT_URL_ENV).as_deref())
    else {
        eprintln!("Invalid public bug report URL");
        return ExitCode::from(78);
    };
    let Ok(world_seed) = parse_world_seed(std::env::var_os(WORLD_SEED_ENV).as_deref()) else {
        eprintln!("Explicit world seed configuration refused");
        return ExitCode::from(78);
    };
    if world_mode.is_preview() && persistence.epoch().is_some() {
        eprintln!("Normal region/surface preview or overworld streaming requires in-memory mode");
        return ExitCode::from(78);
    }
    let supports_region_save = world_mode.supports_region_save();
    if region_save_dir.is_some() && !supports_region_save {
        eprintln!(
            "Region save directory requires normal-region-preview, overworld-streaming or overworld-multiplayer mode"
        );
        return ExitCode::from(78);
    }
    if region_save_dir.is_some() && persistence.epoch().is_some() {
        eprintln!("Region save directory cannot combine with session epoch persistence");
        return ExitCode::from(78);
    }
    let Ok(profile) = ironleaf_playtest_host::assembly::resource_yard_motion_profile() else {
        eprintln!("Controlled resource movement profile refused");
        return ExitCode::from(78);
    };
    let Ok(config) = config
        .with_gameplay(yard_policy.gameplay(profile))
        .with_yard_policy(yard_policy)
        .with_world_mode(world_mode)
        .with_world_seed(world_seed)
        .with_session_policy(session_policy)
        .map(|config| config.with_region_save_dir(region_save_dir))
    else {
        eprintln!("Explicit session policy configuration refused");
        return ExitCode::from(78);
    };
    let Ok(config) = config.with_fall_recovery(std::env::var_os(RECOVER_FALLEN_ENV).as_deref())
    else {
        eprintln!("Invalid multiplayer animal recovery configuration");
        return ExitCode::from(78);
    };
    let has_region_save = config.region_save_dir().is_some();
    let summary = startup_summary(&config, persistence.epoch().is_some());
    if checking {
        println!("Ironleaf config=valid {summary} network=not_started");
        return ExitCode::SUCCESS;
    }
    println!("Ironleaf worker=starting {summary}");
    match railway_playtest::run(config, &persistence) {
        Ok(RailwayOutcome::NoCheckpoint) => ExitCode::SUCCESS,
        Ok(RailwayOutcome::CheckpointConfirmed {
            generation,
            session_result,
        }) => {
            if persistence.after_confirmed_save(generation).is_err() {
                eprintln!(
                    "Confirmed session generation disagrees with explicit epoch; restart refused"
                );
                return ExitCode::from(78);
            }
            if session_result.is_err() {
                eprintln!("Session ended with refusal after its coherent checkpoint was confirmed");
            }
            // Distinct from no-save exits. The parent advances exactly once,
            // never by parsing logs, client data, or discovering a file epoch.
            ExitCode::from(2)
        }
        Err(RailwayError::Setup(reason)) => {
            eprintln!("Original Railway worker setup refused: {reason}");
            ExitCode::from(78)
        }
        Err(RailwayError::Connection(reason)) => {
            eprintln!(
                "Original Railway pre-login/status connection ended: {reason}; authentication not started"
            );
            ExitCode::from(1)
        }
        Err(RailwayError::Session(error)) => {
            // Runtime reasons are code-owned static literals, never error stacks,
            // peer names/addresses, service responses or cryptographic payloads.
            let reason = match error {
                ironleaf_playtest_host::launch::LaunchError::Runtime(reason) => reason,
                ironleaf_playtest_host::launch::LaunchError::SessionStore(_) => {
                    eprintln!("Session storage/custody uncertain; supervised restart refused");
                    return ExitCode::from(78);
                }
                _ if persistence.epoch().is_some() => {
                    eprintln!("Persistent session handback uncertain; supervised restart refused");
                    return ExitCode::from(78);
                }
                _ => "non-runtime session refusal",
            };
            if persistence.epoch().is_some() {
                eprintln!(
                    "Original Railway login/session ended: {reason}; no new confirmed checkpoint"
                );
            } else if has_region_save {
                eprintln!(
                    "Original Railway login/session ended: {reason}; region checkpoint store active"
                );
            } else {
                eprintln!("Original Railway login/session ended: {reason}; world discarded");
            }
            ExitCode::from(1)
        }
    }
}
