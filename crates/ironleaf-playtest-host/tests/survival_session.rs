//! Real acquired custody and owned filesystem tests for the inactive adapter.
use ironleaf_host::slice::SliceHost;
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledMiningRules, ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::MiningTiming,
    survival_resources::{MaterialUnits, SurvivalResourceProfile},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_playtest_host::{
    survival_bridge::{
        BridgeError, BridgeLimits, BridgePolicy, CaptureFence, TrustedBridgeInput, capture_encoded,
    },
    survival_session::{
        AdmissionFailure, PublicationOutcome, ResidentSurvivalSession, SessionError,
        SurvivalSessionPolicy,
    },
};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{ClickButton, Inventory, InventoryAction, ItemId},
    player_motion::MotionProfile,
};
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{HostError, HostStore},
    playable::PlayableLimits,
    survival_record::{SurvivalLimits, decode_survival_record},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn until() -> Instant {
    Instant::now() + Duration::from_secs(20)
}
fn items() -> SurvivalItems {
    SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    }
}
fn config() -> Result<ControlledSurvivalConfig, String> {
    Ok(ControlledSurvivalConfig::new(
        SurvivalResourceProfile::new(
            items(),
            [0, 10, 11, 12, 13, 14].map(BlockState),
            RecipeRules::new(11, 19, 23).map_err(show)?,
            64,
        )
        .map_err(show)?
        .with_protected_solid(BlockState(99))
        .map_err(show)?,
    )
    .with_mining(ControlledMiningRules {
        log: MiningTiming::new(2, 2).map_err(show)?,
        wooden_stone: MiningTiming::new(9, 3).map_err(show)?,
        stone_stone: MiningTiming::new(9, 2).map_err(show)?,
        pickup_delay: 3,
    }))
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 15,
    }
}
fn protected() -> Vec<(LocalBlockPos, BlockState)> {
    (0..16)
        .flat_map(|x| (0..16).map(move |z| (LocalBlockPos { x, y: 0, z }, BlockState(99))))
        .collect()
}
fn input() -> Result<TrustedBridgeInput, String> {
    Ok(TrustedBridgeInput {
        world_id: [1; 16],
        identity: [2; 16],
        rule_binding: [3; 16],
        config: config()?,
        context: context(),
        chunk: ChunkPos { x: 0, z: 0 },
        source_budget: MaterialUnits { wood: 24, stone: 4 },
    })
}
fn limits() -> BridgeLimits {
    BridgeLimits {
        capture_entries: 4096,
        record: SurvivalLimits {
            maximum_bytes: 1_048_576,
            maximum_ground_items: 256,
            maximum_tool_durability: 23,
            playable: PlayableLimits {
                maximum_bytes: 1_048_576,
                maximum_identities: 1,
                world: SnapshotLimits {
                    maximum_bytes: 1_048_576,
                    maximum_entries: 4096,
                },
                actors: ActorRecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_actors: 1,
                    maximum_slots_per_actor: 42,
                    maximum_total_slots: 42,
                },
            },
        },
    }
}
fn policy(
    limits: BridgeLimits,
    motion: Option<MotionProfile>,
) -> Result<SurvivalSessionPolicy, String> {
    SurvivalSessionPolicy::try_new(input()?, &protected(), limits, motion).map_err(show)
}
fn fresh(motion: Option<MotionProfile>) -> Result<FractionalSurvival, String> {
    let mut entries = protected();
    for (x, z, state) in [
        (7, 8, 10),
        (8, 7, 10),
        (9, 8, 10),
        (7, 7, 11),
        (9, 7, 11),
        (7, 9, 11),
        (9, 9, 11),
    ] {
        entries.push((LocalBlockPos { x, y: 1, z }, BlockState(state)));
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    let mut owner = FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config()?,
    )
    .map_err(show)?;
    if let Some(motion) = motion {
        owner.enable_motion(motion).map_err(show)?;
    }
    Ok(owner)
}
fn earned(logs: usize) -> Result<SliceHost, String> {
    let mut owner = fresh(None)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    for (i, (x, z)) in [(7, 8), (8, 7), (9, 8)].into_iter().take(logs).enumerate() {
        let target = BlockPos { x, y: 1, z };
        let sequence = 1 + 2 * i as i32;
        owner
            .prepare_controlled_start(&mut progress, sequence, target)
            .map_err(show)?
            .commit()
            .map_err(show)?;
        for _ in 0..2 {
            let tick = owner.controlled_tick().map_err(show)? + 1;
            owner.prepare_controlled_tick(tick).map_err(show)?.commit();
        }
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(sequence + 1),
                target,
            )
            .map_err(show)?
            .commit();
        let id = owner
            .controlled_ground()
            .map_err(show)?
            .last()
            .ok_or("missing drop")?
            .id;
        assert_eq!(id, (i + 1) as u64);
        for _ in 0..3 {
            let tick = owner.controlled_tick().map_err(show)? + 1;
            owner.prepare_controlled_tick(tick).map_err(show)?.commit();
        }
        owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, id)
            .map_err(show)?
            .commit();
    }
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    assert_eq!(
        view.actor().inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((ItemId(101), logs as u32))
    );
    assert!(view.ground().items().is_empty());
    assert_eq!(view.ground().tick(), 5 * logs as u64);
    assert_eq!(
        view.resources().source,
        MaterialUnits { wood: 24, stone: 4 }
    );
    drop(view);
    SliceHost::from_controlled_owner(owner).map_err(|_| "adopt".into())
}
fn bytes(
    view: &ironleaf_integration::fractional_survival::ControlledSnapshot<'_>,
) -> Result<Vec<u8>, String> {
    let p = BridgePolicy::new(input()?, &protected()).map_err(show)?;
    capture_encoded(view, &p, CaptureFence::observe(view), limits()).map_err(show)
}
fn click(
    session: &mut ResidentSurvivalSession,
    slot: usize,
    button: ClickButton,
) -> Result<(), String> {
    let request = session.controlled_request().map_err(show)?;
    session
        .prepare_controlled_inventory(
            request,
            ControlledAction::Inventory(InventoryAction::Click { slot, button }),
        )
        .map_err(show)?
        .commit();
    Ok(())
}
static SERIAL: AtomicU64 = AtomicU64::new(1);
struct Root {
    path: PathBuf,
    parent: PathBuf,
}
impl Root {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            let path = parent.join(format!(
                "ironleaf-C5-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(show(e)),
            }
        }
        Err("bounded root creation".into())
    }
    fn store(&self) -> Result<HostStore, String> {
        HostStore::open(
            &self.path,
            RecordLimits {
                maximum_bytes: 1_048_576,
                maximum_entries: 4096,
            },
        )
        .map_err(show)
    }
    fn fenced(&self) -> Result<(), String> {
        assert!(self.path.join(".ironleaf-writer.lock").is_file());
        assert!(matches!(
            HostStore::open(
                &self.path,
                RecordLimits {
                    maximum_bytes: 1_048_576,
                    maximum_entries: 4096
                }
            ),
            Err(HostError::AlreadyLocked)
        ));
        Ok(())
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        // Resolve the absolute owned test target inside the recorded temporary
        // parent before recursive removal; do not follow a replaced root link.
        let safe = fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
            && fs::canonicalize(&self.path)
                .is_ok_and(|p| p == self.path && p.parent() == Some(self.parent.as_path()))
            && self
                .path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("ironleaf-C5-"));
        if safe {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[test]
fn acquired_recipe_and_real_platform_checkpoint_resume() -> Result<(), String> {
    let root = Root::new()?;
    let host = earned(1)?;
    let inert_old = bytes(&host.borrow_controlled_snapshot().map_err(show)?)?;
    let mut session = ResidentSurvivalSession::adopt_initial(
        root.store()?,
        host,
        policy(limits(), None)?,
        until(),
    )
    .map_err(show)?;
    let request = session.controlled_request().map_err(show)?;
    let prepared = session
        .prepare_controlled_inventory(
            request,
            ControlledAction::Inventory(InventoryAction::Click {
                slot: 0,
                button: ClickButton::Left,
            }),
        )
        .map_err(show)?;
    drop(prepared);
    assert_eq!(bytes(&session.shared_snapshot().map_err(show)?)?, inert_old);
    click(&mut session, 0, ClickButton::Left)?;
    click(&mut session, 36, ClickButton::Left)?;
    let request = session.controlled_request().map_err(show)?;
    session
        .prepare_controlled_inventory(request, ControlledAction::TakeRecipe)
        .map_err(show)?
        .commit();
    let old_route = session.controlled_request().map_err(show)?;
    let view = session.shared_snapshot().map_err(show)?;
    assert_eq!(
        view.menu().cursor().map(|s| (s.item(), s.count())),
        Some((ItemId(102), 4))
    );
    assert!(view.actor().inventory.slots().iter().all(Option::is_none));
    assert_eq!(
        view.resources().source,
        MaterialUnits { wood: 24, stone: 4 }
    );
    assert_eq!(
        view.resources().destroyed,
        MaterialUnits { wood: 0, stone: 0 }
    );
    assert_eq!(view.ground().next_id(), 2);
    let now = bytes(&view)?;
    drop(view);
    assert_ne!(now, inert_old);
    let first = session.checkpoint(until());
    let file = fs::read(root.path.join("survival.ilpf")).map_err(show)?;
    assert_eq!(&file[..13], b"ILSF\x01\0\0\0\0\0\0\0\x01");
    assert_eq!(&file[13..], now.as_slice());
    let record = decode_survival_record(&file[13..], limits().record).map_err(show)?;
    assert_eq!(
        record.playable.actors.entries[0].inventory[41].map(|s| (s.item, s.count)),
        Some((102, 4))
    );
    if cfg!(windows) {
        assert!(matches!(first, Err(SessionError::Unconfirmed)));
        assert!(session.is_frozen());
        assert_eq!(session.last_confirmed_generation(), None);
        assert_eq!(
            session.outcome(),
            PublicationOutcome::VisibleUnconfirmed { generation: 1 }
        );
        assert!(matches!(
            session.checkpoint(until()),
            Err(SessionError::Frozen)
        ));
        assert!(matches!(
            session.controlled_request(),
            Err(SessionError::Frozen)
        ));
        assert_eq!(bytes(&session.shared_snapshot().map_err(show)?)?, now);
        drop(session);
        root.fenced()?;
    } else if cfg!(unix) {
        assert_eq!(first.map_err(show)?.generation(), 1);
        click(&mut session, 1, ClickButton::Left)?;
        assert_eq!(session.checkpoint(until()).map_err(show)?.generation(), 2);
        let before = bytes(&session.shared_snapshot().map_err(show)?)?;
        drop(session);
        assert!(!root.path.join(".ironleaf-writer.lock").exists());
        let mut resumed = ResidentSurvivalSession::load_confirmed(
            root.store()?,
            policy(limits(), None)?,
            2,
            until(),
        )
        .map_err(show)?;
        assert_eq!(resumed.last_confirmed_generation(), Some(2));
        assert_eq!(bytes(&resumed.shared_snapshot().map_err(show)?)?, before);
        assert!(matches!(
            resumed.prepare_controlled_inventory(old_route, ControlledAction::Close),
            Err(SessionError::Authority(_))
        ));
        click(&mut resumed, 1, ClickButton::Left)?;
        assert_eq!(
            resumed
                .shared_snapshot()
                .map_err(show)?
                .menu()
                .cursor()
                .map(|s| (s.item(), s.count())),
            Some((ItemId(102), 4))
        );
        assert_eq!(resumed.checkpoint(until()).map_err(show)?.generation(), 3);
        drop(resumed);
        assert!(!root.path.join(".ironleaf-writer.lock").exists());
    } else {
        return Err("platform durability not qualified".into());
    }
    Ok(())
}

#[test]
fn real_quota_growth_refuses_before_store_then_merge_remains_usable() -> Result<(), String> {
    let root = Root::new()?;
    let host = earned(2)?;
    let n = bytes(&host.borrow_controlled_snapshot().map_err(show)?)?.len();
    let mut small = limits();
    small.record.maximum_bytes = n;
    small.record.playable.maximum_bytes = n;
    small.record.playable.world.maximum_bytes = n;
    small.record.playable.actors.maximum_bytes = n;
    let mut session =
        ResidentSurvivalSession::adopt_initial(root.store()?, host, policy(small, None)?, until())
            .map_err(show)?;
    click(&mut session, 0, ClickButton::Right)?;
    let before = bytes(&session.shared_snapshot().map_err(show)?)?;
    assert!(before.len() > n);
    assert!(matches!(
        session.checkpoint(until()),
        Err(SessionError::Bridge(_))
    ));
    assert!(!session.is_frozen());
    assert_eq!(session.last_confirmed_generation(), None);
    assert_eq!(bytes(&session.shared_snapshot().map_err(show)?)?, before);
    assert!(!root.path.join("survival.ilpf").exists());
    click(&mut session, 0, ClickButton::Left)?;
    assert_eq!(
        session
            .shared_snapshot()
            .map_err(show)?
            .actor()
            .inventory
            .slots()[0]
            .map(|s| s.count()),
        Some(2)
    );
    assert!(
        session
            .shared_snapshot()
            .map_err(show)?
            .menu()
            .cursor()
            .is_none()
    );
    let result = session.checkpoint(until());
    if cfg!(unix) {
        assert_eq!(result.map_err(show)?.generation(), 1);
    } else {
        assert!(matches!(result, Err(SessionError::Unconfirmed)));
    }
    drop(session);
    Ok(())
}

#[test]
fn actual_retained_temporary_freezes_and_keeps_every_byte() -> Result<(), String> {
    let root = Root::new()?;
    let host = earned(1)?;
    let mut session = ResidentSurvivalSession::adopt_initial(
        root.store()?,
        host,
        policy(limits(), None)?,
        until(),
    )
    .map_err(show)?;
    let before = bytes(&session.shared_snapshot().map_err(show)?)?;
    fs::write(
        root.path.join("survival.ilpf.tmp"),
        b"owned partial evidence",
    )
    .map_err(show)?;
    assert!(matches!(
        session.checkpoint(until()),
        Err(SessionError::Store(_))
    ));
    assert_eq!(
        session.outcome(),
        PublicationOutcome::StoreRefusedOrUncertain
    );
    assert!(session.is_frozen());
    assert_eq!(session.last_confirmed_generation(), None);
    assert_eq!(bytes(&session.shared_snapshot().map_err(show)?)?, before);
    assert_eq!(
        fs::read(root.path.join("survival.ilpf.tmp")).map_err(show)?,
        b"owned partial evidence"
    );
    assert!(!root.path.join("survival.ilpf").exists());
    assert!(matches!(
        session.checkpoint(until()),
        Err(SessionError::Frozen)
    ));
    let retained = session.into_retained_parts();
    assert_eq!(
        bytes(&retained.shared_snapshot().map_err(show)?.ok_or("owner")?)?,
        before
    );
    drop(retained);
    root.fenced()?;
    Ok(())
}

#[test]
fn admission_errors_ignore_propagation_and_complete_envelope_keep_lock() -> Result<(), String> {
    for mode in 0..3 {
        let root = Root::new()?;
        let host = earned(1)?;
        let before = bytes(&host.borrow_controlled_snapshot().map_err(show)?)?;
        let mut zero = limits();
        zero.capture_entries = 0;
        let failure = ResidentSurvivalSession::adopt_initial(
            root.store()?,
            host,
            policy(zero, None)?,
            until(),
        )
        .err()
        .ok_or("expected error")?;
        assert!(matches!(
            failure.error(),
            SessionError::Bridge(BridgeError::Capture(_))
        ));
        assert_eq!(
            bytes(
                &failure
                    .retained()
                    .shared_snapshot()
                    .map_err(show)?
                    .ok_or("owner")?
            )?,
            before
        );
        match mode {
            0 => drop(failure),
            1 => {
                #[allow(
                    clippy::result_large_err,
                    reason = "exercise original inline complete-custody propagation without allocation"
                )]
                fn propagate(f: AdmissionFailure) -> Result<(), AdmissionFailure> {
                    Err::<(), AdmissionFailure>(f)?;
                    Ok(())
                }
                drop(propagate(failure).err().ok_or("propagated error")?);
            }
            _ => {
                let retained = failure.into_retained_parts();
                assert_eq!(
                    bytes(&retained.shared_snapshot().map_err(show)?.ok_or("owner")?)?,
                    before
                );
                drop(retained);
            }
        }
        root.fenced()?;
    }
    let root = Root::new()?;
    let session = ResidentSurvivalSession::adopt_initial(
        root.store()?,
        earned(1)?,
        policy(limits(), None)?,
        until(),
    )
    .map_err(show)?;
    drop(session);
    root.fenced()?;
    Ok(())
}

#[test]
fn complete_context_motion_and_configuration_gate_precedes_zero_quota() -> Result<(), String> {
    let base_motion = MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?;
    for case in 0..11 {
        let root = Root::new()?;
        let mut expected = input()?;
        let actual_motion = if case >= 4 && case != 9 {
            Some(base_motion)
        } else {
            None
        };
        let mut selected = actual_motion;
        match case {
            0 => expected.context.dimension_id = 1,
            1 => expected.context.biome_id = 1,
            2 => expected.context.minimum_y = -1,
            3 => expected.context.maximum_y = 16,
            4 => selected = Some(MotionProfile::new(0.43, 0.08, 0.98, 1.2).map_err(show)?),
            5 => selected = Some(MotionProfile::new(0.42, 0.09, 0.98, 1.2).map_err(show)?),
            6 => selected = Some(MotionProfile::new(0.42, 0.08, 0.97, 1.2).map_err(show)?),
            7 => selected = Some(MotionProfile::new(0.42, 0.08, 0.98, 1.1).map_err(show)?),
            8 => selected = None,
            9 => selected = Some(base_motion),
            _ => expected.config = ControlledSurvivalConfig::new(config()?.profile()),
        }
        let owner = SliceHost::from_controlled_owner(fresh(actual_motion)?).map_err(|_| "host")?;
        let before = bytes(&owner.borrow_controlled_snapshot().map_err(show)?)?;
        let mut zero = limits();
        zero.capture_entries = 0;
        let p =
            SurvivalSessionPolicy::try_new(expected, &protected(), zero, selected).map_err(show)?;
        let failure = ResidentSurvivalSession::adopt_initial(root.store()?, owner, p, until())
            .err()
            .ok_or("policy mismatch")?;
        assert!(matches!(failure.error(), SessionError::Policy));
        assert_eq!(
            bytes(
                &failure
                    .retained()
                    .shared_snapshot()
                    .map_err(show)?
                    .ok_or("owner")?
            )?,
            before
        );
        assert!(!root.path.join("survival.ilpf").exists());
        drop(failure);
        root.fenced()?;
    }
    Ok(())
}

#[test]
fn missing_wrong_generation_corruption_and_existing_target_never_initialize() -> Result<(), String>
{
    for (kind, generation) in [(0, 0), (1, 1), (2, 2)] {
        let root = Root::new()?;
        if kind == 2 {
            fs::write(root.path.join("survival.ilpf"), b"corrupt").map_err(show)?;
        }
        let failure = ResidentSurvivalSession::load_confirmed(
            root.store()?,
            policy(limits(), None)?,
            generation,
            until(),
        )
        .err()
        .ok_or("resume must refuse")?;
        assert!(
            failure
                .retained()
                .shared_snapshot()
                .map_err(show)?
                .is_none()
        );
        assert!(failure.retained().loaded().is_none());
        drop(failure);
        root.fenced()?;
        if kind == 2 {
            assert_eq!(
                fs::read(root.path.join("survival.ilpf")).map_err(show)?,
                b"corrupt"
            );
        }
    }
    let root = Root::new()?;
    fs::write(
        root.path.join("survival.ilpf"),
        b"unrecognized existing target",
    )
    .map_err(show)?;
    let host = earned(1)?;
    let before = bytes(&host.borrow_controlled_snapshot().map_err(show)?)?;
    let failure = ResidentSurvivalSession::adopt_initial(
        root.store()?,
        host,
        policy(limits(), None)?,
        until(),
    )
    .err()
    .ok_or("existing target")?;
    assert_eq!(
        bytes(
            &failure
                .retained()
                .shared_snapshot()
                .map_err(show)?
                .ok_or("owner")?
        )?,
        before
    );
    assert_eq!(
        fs::read(root.path.join("survival.ilpf")).map_err(show)?,
        b"unrecognized existing target"
    );
    drop(failure);
    root.fenced()?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn actual_confirmed_load_failures_retain_receipted_data_and_never_fallback() -> Result<(), String> {
    for case in 0..4 {
        let root = Root::new()?;
        let mut original = ResidentSurvivalSession::adopt_initial(
            root.store()?,
            earned(1)?,
            policy(limits(), None)?,
            until(),
        )
        .map_err(show)?;
        assert_eq!(original.checkpoint(until()).map_err(show)?.generation(), 1);
        drop(original);
        let file = fs::read(root.path.join("survival.ilpf")).map_err(show)?;
        let failure = match case {
            0 => ResidentSurvivalSession::adopt_initial(
                root.store()?,
                earned(1)?,
                policy(limits(), None)?,
                until(),
            )
            .err()
            .ok_or("existing target")?,
            1 => ResidentSurvivalSession::load_confirmed(
                root.store()?,
                policy(limits(), None)?,
                2,
                until(),
            )
            .err()
            .ok_or("wrong epoch")?,
            2 => {
                let mut zero = limits();
                zero.capture_entries = 0;
                ResidentSurvivalSession::load_confirmed(
                    root.store()?,
                    policy(zero, None)?,
                    1,
                    until(),
                )
                .err()
                .ok_or("projection quota")?
            }
            _ => ResidentSurvivalSession::load_confirmed(
                root.store()?,
                policy(
                    limits(),
                    Some(MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?),
                )?,
                1,
                until(),
            )
            .err()
            .ok_or("motion option")?,
        };
        if case == 0 {
            assert!(matches!(failure.error(), SessionError::ExistingTarget));
        }
        if case >= 2 {
            let loaded = failure
                .retained()
                .loaded()
                .ok_or("actual privately receipted load retained")?;
            assert_eq!(loaded.receipt().generation(), 1);
            assert_eq!(
                loaded.receipt().durability(),
                ironleaf_storage::host::Durability::FileAndDirectorySynced
            );
            assert_eq!(
                loaded.record(),
                &decode_survival_record(&file[13..], limits().record).map_err(show)?
            );
        }
        if case == 3 {
            assert!(matches!(failure.error(), SessionError::Policy));
            assert!(
                failure
                    .retained()
                    .shared_snapshot()
                    .map_err(show)?
                    .is_some()
            );
        }
        assert_eq!(
            fs::read(root.path.join("survival.ilpf")).map_err(show)?,
            file
        );
        let retained = failure.into_retained_parts();
        drop(retained);
        root.fenced()?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn actual_newer_target_refuses_without_adopting_its_generation() -> Result<(), String> {
    let root = Root::new()?;
    let mut session = ResidentSurvivalSession::adopt_initial(
        root.store()?,
        earned(2)?,
        policy(limits(), None)?,
        until(),
    )
    .map_err(show)?;
    assert_eq!(session.checkpoint(until()).map_err(show)?.generation(), 1);
    let inert_old = bytes(&session.shared_snapshot().map_err(show)?)?;
    click(&mut session, 0, ClickButton::Right)?;
    let current = bytes(&session.shared_snapshot().map_err(show)?)?;
    assert_ne!(inert_old, current);
    // Explicit owned fixture simulates an external file replacement. A normal
    // cooperating second HostStore cannot open while this writer holds its lock.
    let mut newer = b"ILSF\x01".to_vec();
    newer.extend_from_slice(&2u64.to_be_bytes());
    newer.extend_from_slice(&current);
    fs::write(root.path.join("survival.ilpf"), &newer).map_err(show)?;
    assert!(matches!(
        session.checkpoint(until()),
        Err(SessionError::Store(_))
    ));
    assert!(session.is_frozen());
    assert_eq!(session.last_confirmed_generation(), Some(1));
    assert_eq!(bytes(&session.shared_snapshot().map_err(show)?)?, current);
    assert_eq!(
        fs::read(root.path.join("survival.ilpf")).map_err(show)?,
        newer
    );
    assert!(matches!(
        session.checkpoint(until()),
        Err(SessionError::Frozen)
    ));
    drop(session);
    root.fenced()?;
    Ok(())
}

#[test]
fn expired_prepublication_deadline_preserves_source_and_next_action() -> Result<(), String> {
    let root = Root::new()?;
    let mut session = ResidentSurvivalSession::adopt_initial(
        root.store()?,
        earned(1)?,
        policy(limits(), None)?,
        until(),
    )
    .map_err(show)?;
    let before = bytes(&session.shared_snapshot().map_err(show)?)?;
    assert!(matches!(
        session.checkpoint(Instant::now()),
        Err(SessionError::Deadline)
    ));
    assert!(!session.is_frozen());
    assert_eq!(session.last_confirmed_generation(), None);
    assert_eq!(bytes(&session.shared_snapshot().map_err(show)?)?, before);
    assert!(!root.path.join("survival.ilpf").exists());
    click(&mut session, 0, ClickButton::Left)?;
    assert_eq!(
        session
            .shared_snapshot()
            .map_err(show)?
            .menu()
            .cursor()
            .map(|s| (s.item(), s.count())),
        Some((ItemId(101), 1))
    );
    drop(session);
    root.fenced()?;
    Ok(())
}
