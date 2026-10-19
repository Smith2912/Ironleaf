//! Original programmatic selection tests. No launcher, listener or auth is run.
use crate::{
    assembly,
    config::{Config, FinitePolicy, WORLD_NAMESPACE, WorldMode},
    dev_config::{self, DevCommand},
    gameplay_mode::GameplayMode,
    launch::{self, Launch},
    railway_config::RailwayConfig,
};
use ironleaf_host::{
    candidate_bootstrap::CandidateBootstrap, session_custody::SessionCustody, slice::SliceHost,
};
use ironleaf_integration::{
    flat_initialization::FlatContext, fractional_survival::ResourceModeConfig,
    mining_harvest::HarvestPolicy, mining_progress::MiningTiming,
    mining_resources::MiningResourceProfile,
};
use ironleaf_model::BlockState;
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{
    inventory::{ClickButton, InventoryAction, ItemId},
    player_motion::MotionProfile,
};

const UUID: &str = "01010101-0101-0101-0101-010101010101";
const ID: [u8; 16] = [1; 16];
const WORLD: &str = "/var/lib/ironleaf-playtest/programmatic-selection";
fn show(value: impl std::fmt::Debug) -> String {
    format!("{value:?}")
}
fn profile() -> Result<MotionProfile, String> {
    MotionProfile::new(0.375, 0.0625, 0.75, 3.0).map_err(show)
}
fn resources() -> Result<ResourceModeConfig, String> {
    resource_profile(
        MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)?,
    )
}
fn resource_profile(profile: MiningResourceProfile) -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        profile,
        MiningTiming::new(7, 3).map_err(show)?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 1024,
        },
        0,
        0,
        0.0,
    )
    .map_err(show)
}
fn modes() -> Result<[GameplayMode; 5], String> {
    Ok([
        GameplayMode::GroundOnly,
        GameplayMode::Motion {
            profile: profile()?,
        },
        GameplayMode::ResourceHand {
            profile: profile()?,
            resources: resources()?,
        },
        GameplayMode::ResourceYardLegacy8 {
            profile: profile()?,
        },
        GameplayMode::ResourceYard {
            profile: profile()?,
        },
    ])
}
fn dev() -> Result<crate::dev_config::DevConfig, String> {
    match dev_config::parse(&["--serve", "--port", "25566", "--allow-uuid", UUID]).map_err(show)? {
        DevCommand::Serve(value) => Ok(value),
        _ => Err("expected pure development config".into()),
    }
}
fn ordinary() -> Result<Config, String> {
    Config::checked("127.0.0.1:25566", WORLD)
        .map_err(show)?
        .with_allowed_uuid(UUID)
        .map_err(show)?
        .with_resume_epoch("17")
        .map_err(show)
}
fn resource_mode() -> Result<GameplayMode, String> {
    Ok(GameplayMode::ResourceHand {
        profile: profile()?,
        resources: resources()?,
    })
}
fn resource_template(policy: SessionPolicy) -> Result<CandidateBootstrap, String> {
    let config = RailwayConfig::new(UUID)
        .map_err(show)?
        .with_gameplay(resource_mode()?);
    assembly::assemble_gameplay(policy, config.gameplay()).map(|(_, value)| value)
}

// A real original owner, with a retained cursor and nine committed logical
// intervals. No fabricated saved-clock metadata or replacement ledger is used.
fn saved_resource_custody() -> Result<SessionCustody, String> {
    let parts = resource_template(SessionPolicy::Railway60)?
        .into_session_parts()
        .map_err(show)?;
    let mut host = SliceHost::restore_resource_mode(
        parts,
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        },
        resources()?,
        Some((profile()?, 0)),
    )
    .map_err(show)?;
    host.prepare_inventory(InventoryAction::Click {
        slot: 0,
        button: ClickButton::Right,
    })
    .map_err(show)?
    .commit();
    for tick in 1..=9 {
        let ar = host.actor().map_err(show)?.revision;
        let wr = host.editor().revision();
        host.prepare_motion_step(ar, wr, tick, [0.0; 2], 256)
            .map_err(show)?
            .commit();
    }
    let custody =
        SessionCustody::from_motion_parts(host.into_motion_session_parts().map_err(show)?, ID);
    let record = custody.record(WORLD_NAMESPACE).map_err(show)?;
    SessionCustody::from_record(&record, 1).map_err(show)
}

#[test]
fn unchanged_config_constructors_and_cli_parsers_still_choose_ground_only() -> Result<(), String> {
    assert_eq!(GameplayMode::default(), GameplayMode::GroundOnly);
    assert_eq!(
        Config::checked("127.0.0.1:25566", WORLD)
            .map_err(show)?
            .gameplay(),
        GameplayMode::GroundOnly
    );
    for command in ["--serve", "--check-config"] {
        let parsed = launch::parse_launch(&[
            command,
            "--bind",
            "127.0.0.1:25566",
            "--fresh-world",
            WORLD,
            "--allow-uuid",
            UUID,
        ])
        .map_err(show)?;
        let config = match parsed {
            Launch::Serve(value) | Launch::CheckConfig(value) => value,
            _ => return Err("expected config".into()),
        };
        assert_eq!(config.gameplay(), GameplayMode::GroundOnly);
        assert_eq!(config.world_mode(), WorldMode::Fresh);
        let parsed = dev_config::parse(&[command, "--allow-uuid", UUID]).map_err(show)?;
        let config = match parsed {
            DevCommand::Serve(value) | DevCommand::Check(value) => value,
            _ => return Err("expected dev config".into()),
        };
        assert_eq!(config.gameplay(), GameplayMode::GroundOnly);
    }
    let Launch::CheckConfig(check) = launch::parse_launch(&["--check-config"]).map_err(show)?
    else {
        return Err("expected check config".into());
    };
    assert_eq!(check.gameplay(), GameplayMode::GroundOnly);
    let railway = RailwayConfig::new(UUID).map_err(show)?;
    assert_eq!(railway.gameplay(), GameplayMode::GroundOnly);
    assert_eq!(railway.bind().to_string(), "0.0.0.0:25565");
    Ok(())
}

#[test]
fn programmatic_mode_changes_retain_bind_membership_epoch_world_and_finite_policy()
-> Result<(), String> {
    for mode in modes()? {
        let config = ordinary()?.with_gameplay(mode);
        assert_eq!(config.gameplay(), mode);
        assert_eq!(config.bind().to_string(), "127.0.0.1:25566");
        assert_eq!(config.fresh_world(), std::path::Path::new(WORLD));
        assert_eq!(config.world_mode(), WorldMode::Resume { epoch: 17 });
        assert_eq!(config.policy(), FinitePolicy::FIXED);
        assert!(config.membership().contains(&ID));
        assert!(!config.membership().contains(&[2; 16]));
        assert!(!config.compression_enabled());
        let dev = dev()?.with_gameplay(mode);
        assert_eq!(dev.gameplay(), mode);
        assert_eq!(dev.bind().to_string(), "127.0.0.1:25566");
        assert!(dev.membership().contains(&ID));
        assert!(!dev.membership().contains(&[2; 16]));
        let railway = RailwayConfig::new(UUID).map_err(show)?.with_gameplay(mode);
        assert_eq!(railway.gameplay(), mode);
        assert_eq!(railway.bind().to_string(), "0.0.0.0:25565");
        assert!(railway.membership().contains(&ID));
        assert!(!railway.membership().contains(&[2; 16]));
    }
    Ok(())
}

#[test]
fn selector_builds_actual_owned_modes_with_callers_fixed_policy_and_eight_items()
-> Result<(), String> {
    for policy in [SessionPolicy::Diagnostic, SessionPolicy::Railway60] {
        for mode in modes()? {
            let (exchange, bootstrap) = assembly::assemble_gameplay(policy, mode)?;
            assert!(exchange.is_initial_output_boundary());
            assert_eq!(bootstrap.policy(), policy);
            assert_eq!(
                bootstrap.queued_bootstrap(),
                ironleaf_host::candidate_bootstrap::BOOTSTRAP_PACKETS
            );
            assert!(!bootstrap.ready_for_actions());
            let host = bootstrap.gameplay().host();
            assert_eq!(host.policy(), policy);
            assert_eq!(
                host.actor()
                    .map_err(show)?
                    .inventory
                    .slots()
                    .iter()
                    .flatten()
                    .map(|stack| u64::from(stack.count()))
                    .sum::<u64>(),
                if matches!(
                    mode,
                    GameplayMode::ResourceYard { .. } | GameplayMode::ResourceYardLegacy8 { .. }
                ) {
                    9
                } else {
                    8
                }
            );
            assert_eq!(
                host.actor()
                    .map_err(show)?
                    .inventory
                    .slots()
                    .iter()
                    .flatten()
                    .filter(|stack| stack.item() == ItemId(23))
                    .map(|stack| stack.count())
                    .sum::<u32>(),
                8
            );
            assert!(host.cursor().is_none());
            match mode {
                GameplayMode::GroundOnly => {
                    assert!(host.motion_snapshot().is_none());
                    assert!(host.resource_config().is_none());
                }
                GameplayMode::Motion { profile } => {
                    assert!(host.motion_snapshot().is_some());
                    assert_eq!(host.motion_profile(), Some(profile));
                    assert_eq!(host.motion_tick(), Some(0));
                    assert!(host.resource_config().is_none());
                }
                GameplayMode::ResourceHand { profile, resources } => {
                    assert_eq!(host.motion_profile(), Some(profile));
                    assert_eq!(host.motion_tick(), Some(0));
                    assert_eq!(host.resource_config(), Some(resources));
                    let saved = host
                        .resource_snapshot()
                        .map_err(show)?
                        .ok_or("missing resource owner")?;
                    assert_eq!(saved.ledger.material_budget, 791);
                    assert_eq!(saved.ledger.tool_budget, 0);
                    assert_eq!(saved.ledger.destroyed_material, 0);
                    assert_eq!(saved.ground.tick, 0);
                    assert!(saved.ground.entries.is_empty());
                }
                GameplayMode::ResourceYard { profile } => {
                    assert_eq!(host.motion_profile(), Some(profile));
                    assert_eq!(
                        host.resource_config(),
                        Some(assembly::resource_yard_config()?)
                    );
                }
                GameplayMode::ResourceYardLegacy8 { profile } => {
                    assert_eq!(host.motion_profile(), Some(profile));
                    assert_eq!(
                        host.resource_config(),
                        Some(assembly::resource_yard_config_for(
                            crate::yard_policy::YardPolicy::Legacy8
                        )?)
                    );
                    assert_eq!(host.actor().map_err(show)?.inventory.max_count(), 8);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn cli_cannot_activate_programmatic_gameplay_modes() {
    for (flag, value) in [
        ("--gameplay", "motion"),
        ("--motion", "true"),
        ("--resource-hand", "true"),
        ("--gameplay", "resource-hand"),
    ] {
        assert!(
            launch::parse_launch(&[
                "--serve",
                "--bind",
                "127.0.0.1:25566",
                "--fresh-world",
                WORLD,
                "--allow-uuid",
                UUID,
                flag,
                value
            ])
            .is_err()
        );
        assert!(dev_config::parse(&["--serve", "--allow-uuid", UUID, flag, value]).is_err());
    }
}

#[test]
fn unqualified_hand_mappings_and_nonfinite_profiles_refuse_through_existing_validation()
-> Result<(), String> {
    assert!(MotionProfile::new(f64::NAN, 0.0625, 0.75, 3.0).is_err());
    assert!(MiningTiming::new(0, 3).is_err());
    for (material, item, limit) in [(8, 23, 8), (9, 25, 8), (9, 23, 4)] {
        let resources = resource_profile(
            MiningResourceProfile::new(BlockState(material), ItemId(item), limit, ItemId(24), 10)
                .map_err(show)?,
        )?;
        for policy in [SessionPolicy::Diagnostic, SessionPolicy::Railway60] {
            let mode = GameplayMode::ResourceHand {
                profile: profile()?,
                resources,
            };
            let config = RailwayConfig::new(UUID).map_err(show)?.with_gameplay(mode);
            assert!(assembly::assemble_gameplay(policy, config.gameplay()).is_err());
        }
    }
    Ok(())
}

#[test]
fn selected_profiles_survive_borrowed_reprojection_at_saved_tick_with_cursor() -> Result<(), String>
{
    let saved = saved_resource_custody()?;
    let before = saved.record(WORLD_NAMESPACE).map_err(show)?;
    assert_eq!(saved.item_count(), 8);
    assert_eq!(saved.cursor().cursor().map(|stack| stack.count()), Some(4));
    let (_, template) = assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        dev()?.with_gameplay(resource_mode()?).gameplay(),
    )?;
    let mut projected = assembly::bootstrap_from_template(&saved, &template)?;
    let mut direct = assembly::bootstrap_from_resource_hand_session(
        &saved,
        SessionPolicy::Railway60,
        profile()?,
        resources()?,
    )?;
    for value in [&projected, &direct] {
        assert_eq!(value.policy(), SessionPolicy::Railway60);
        assert_eq!(value.gameplay().ground_tick(), 9);
        assert_eq!(value.gameplay().host().motion_profile(), Some(profile()?));
        assert_eq!(
            value.gameplay().host().resource_config(),
            Some(resources()?)
        );
        assert_eq!(
            value.gameplay().host().motion_snapshot(),
            saved.motion_snapshot()
        );
        assert_eq!(value.gameplay().host().cursor(), saved.cursor().cursor());
        assert_eq!(
            value.gameplay().host().resource_snapshot().map_err(show)?,
            saved.resource_snapshot().cloned()
        );
    }
    while let Some(left) = projected.pop_output() {
        let right = direct.pop_output().ok_or("projection output mismatch")?;
        assert_eq!(left.id(), right.id());
        assert_eq!(left.as_bytes(), right.as_bytes());
    }
    assert!(direct.pop_output().is_none());
    assert_eq!(saved.record(WORLD_NAMESPACE).map_err(show)?, before);
    let terminal =
        SessionCustody::from_motion_parts(projected.into_session_parts().map_err(show)?, ID);
    assert_eq!(terminal.record(WORLD_NAMESPACE).map_err(show)?, before);
    assert_eq!(template.gameplay().ground_tick(), 0);
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_selected_saved_resource_reservation_matches_post_identity_projection() -> Result<(), String>
{
    use crate::session_custody::SessionStore;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root {
        path: PathBuf,
        base: PathBuf,
    }
    impl Drop for Root {
        fn drop(&mut self) {
            if self.path.parent() == Some(self.base.as_path())
                && self.path.file_name().is_some_and(|name| {
                    name.to_string_lossy()
                        .starts_with("ironleaf-gameplay-selection-")
                })
            {
                let _ = fs::remove_dir_all(&self.path);
            }
        }
    }
    let base = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
    let mut root = None;
    for _ in 0..32 {
        let path = base.join(format!(
            "ironleaf-gameplay-selection-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&path) {
            Ok(()) => {
                root = Some(Root {
                    path,
                    base: base.clone(),
                });
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(show(error)),
        }
    }
    let root = root.ok_or("owned temporary-root limit")?;
    let template = resource_template(SessionPolicy::Railway60)?;
    let (store, _) = SessionStore::open(&root.path, None)
        .map_err(show)?
        .prepare_bootstrap_reservation(&template)
        .map_err(show)?;
    drop(
        store
            .checkpoint(
                saved_resource_custody()?,
                Instant::now() + Duration::from_secs(5),
            )
            .map_err(show)?,
    );
    let store = SessionStore::open(&root.path, Some(1)).map_err(show)?;
    let (store, reservation) = store
        .prepare_bootstrap_reservation(&template)
        .map_err(show)?;
    let mut reservation = reservation.ok_or("saved reservation missing")?;
    let saved = store.resumed().ok_or("borrowed saved owner missing")?;
    let before = saved.record(WORLD_NAMESPACE).map_err(show)?;
    let mut admitted = assembly::bootstrap_from_template(saved, &template)?;
    for value in [&reservation, &admitted] {
        assert_eq!(value.gameplay().ground_tick(), 9);
        assert_eq!(value.gameplay().host().motion_profile(), Some(profile()?));
        assert_eq!(
            value.gameplay().host().resource_config(),
            Some(resources()?)
        );
        assert_eq!(value.policy(), SessionPolicy::Railway60);
    }
    assert_eq!(reservation.staged_bytes(), admitted.staged_bytes());
    while let Some(left) = reservation.pop_output() {
        let right = admitted.pop_output().ok_or("missing admitted output")?;
        assert_eq!(left.id(), right.id());
        assert_eq!(left.as_bytes(), right.as_bytes());
    }
    assert!(admitted.pop_output().is_none());
    assert_eq!(saved.record(WORLD_NAMESPACE).map_err(show)?, before);
    assert!(saved.matches_identity(&ID)); // Synthetic binding, not authentication.
    Ok(())
}
