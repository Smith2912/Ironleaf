//! Original finite policy regressions; synthetic identities are not authentication.
#[path = "resource_yard_tests.rs"]
mod resource_yard_tests;
use super::*;
use ironleaf_host::{candidate_bootstrap::CandidateBootstrap, slice::SliceHost};
use ironleaf_integration::{
    flat_initialization::FlatContext, fractional_survival::ResourceModeConfig,
    mining_harvest::HarvestPolicy, mining_progress::MiningTiming,
    mining_resources::MiningResourceProfile,
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{inventory::ItemId, player_motion::MotionProfile};
use ironleaf_storage::{
    actors::{StoredStack, StoredToolWear},
    playable::{PlayableRecord, validate_playable_record},
    resources::StoredGroundItem,
};
use ironleaf_world::LocalBlockPos;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

const ID: [u8; 16] = [7; 16];
const POLICY: SessionPolicy = SessionPolicy::Diagnostic;
fn show(value: impl std::fmt::Debug) -> String {
    format!("{value:?}")
}
fn physics() -> Result<MotionProfile, String> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)
}
fn config() -> Result<ResourceModeConfig, String> {
    with_profile(
        MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)?,
    )
}
fn with_profile(profile: MiningResourceProfile) -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        profile,
        MiningTiming::new(4, 2).map_err(show)?,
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
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    }
}
fn template() -> Result<CandidateBootstrap, String> {
    crate::assembly::assemble_resource_hand_motion(POLICY, physics()?, config()?)
        .map(|(_, value)| value)
}
fn fresh_custody() -> Result<SessionCustody, String> {
    Ok(SessionCustody::from_motion_parts(
        template()?.into_session_parts().map_err(show)?,
        ID,
    ))
}
fn record(value: &SessionCustody) -> Result<PlayableRecord, String> {
    value.record(crate::config::WORLD_NAMESPACE).map_err(show)
}
fn decoded(value: &PlayableRecord) -> Result<SessionCustody, String> {
    SessionCustody::from_record(value, 1).map_err(show)
}
fn fresh_record() -> Result<PlayableRecord, String> {
    record(&fresh_custody()?)
}
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(5)
}
fn expected_hand(store: &SessionStore) -> Result<HandResourceBoundary, String> {
    match store.expected_resources {
        ResourceAuthority::Hand(value) => Ok(value),
        _ => Err("missing hand authority".into()),
    }
}

// Exhaust the actual eight owned items through original prepared placements.
// This creates no replacement ledger and advances exactly nine original ticks.
fn exhausted_record() -> Result<PlayableRecord, String> {
    let parts = template()?.into_session_parts().map_err(show)?;
    let mut owner =
        SliceHost::restore_resource_mode(parts, context(), config()?, Some((physics()?, 0)))
            .map_err(show)?;
    for z in 6..=9 {
        for y in 1..=2 {
            let ar = owner.actor().map_err(show)?.revision;
            let wr = owner.editor().revision();
            owner
                .prepare_resource_placement(ar, wr, BlockPos { x: 9, y, z }, BlockState(2), 0)
                .map_err(show)?
                .commit();
        }
    }
    for tick in 1..=9 {
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        owner
            .prepare_motion_step(ar, wr, tick, [0.0; 2], 256)
            .map_err(show)?
            .commit();
    }
    record(&SessionCustody::from_motion_parts(
        owner.into_motion_session_parts().map_err(show)?,
        ID,
    ))
}

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root {
    path: PathBuf,
    base: PathBuf,
}
impl Root {
    fn new() -> Result<Self, String> {
        let base = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            let path = base.join(format!(
                "ironleaf-resource-hand-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, base }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned temporary-root attempt limit".into())
    }
    fn no_checkpoint(&self) {
        assert!(!self.path.join("playable.ilpf").exists());
        assert!(!self.path.join("playable.ilpf.tmp").exists());
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        // Remove only this exclusively created direct child of the captured root.
        if self.path.parent() == Some(self.base.as_path())
            && self.path.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .starts_with("ironleaf-resource-hand-")
            })
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
fn assert_retained_failure(
    root: &Root,
    failure: CustodyStoreFailure,
    expected: &PlayableRecord,
) -> Result<(), String> {
    assert_eq!(failure.error, CustodyStoreError::Record);
    assert!(failure.owner.as_ref().ok_or("lost writer")?.frozen);
    assert_eq!(
        record(failure.custody.as_ref().ok_or("lost custody")?)?,
        *expected
    );
    assert!(
        failure
            .custody
            .as_ref()
            .ok_or("identity")?
            .matches_identity(&expected.identities[0].key)
    );
    root.no_checkpoint();
    assert!(SessionStore::open(&root.path, None).is_err());
    drop(failure);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    assert!(SessionStore::open(&root.path, None).is_err());
    Ok(())
}

#[test]
fn fresh_budget_comes_from_complete_yard_and_only_supported_explicit_profile() -> Result<(), String>
{
    let bootstrap = template()?;
    let owner = bootstrap.gameplay().host();
    let resources = owner
        .resource_snapshot()
        .map_err(show)?
        .ok_or("missing fresh resources")?;
    assert_eq!(resources.ledger.material_budget, 791);
    assert_eq!(resources.ledger.tool_budget, 0);
    assert_eq!(resources.ledger.destroyed_material, 0);
    assert_eq!(resources.ledger.spent_wear, 0);
    assert_eq!(resources.ledger.broken_tools, 0);
    assert_eq!(resources.ground.tick, 0);
    assert_eq!(resources.ground.next_id, 1);
    assert!(resources.ground.entries.is_empty());
    assert_eq!(owner.editor().revision(), 0);
    assert_eq!(owner.editor().persisted_generation(), None);
    assert_eq!(
        owner
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .flatten()
            .map(|s| u64::from(s.count()))
            .sum::<u64>(),
        8
    );
    for (material, item, limit) in [(8, 23, 8), (9, 25, 8), (9, 23, 4)] {
        let bad = with_profile(
            MiningResourceProfile::new(BlockState(material), ItemId(item), limit, ItemId(24), 10)
                .map_err(show)?,
        )?;
        assert!(crate::assembly::assemble_resource_hand_motion(POLICY, physics()?, bad).is_err());
    }
    Ok(())
}

#[test]
fn exhausted_saved_clock_and_budget_survive_both_borrowed_projections_and_terminal()
-> Result<(), String> {
    let before = exhausted_record()?;
    let saved = decoded(&before)?;
    assert_eq!(saved.item_count(), 0);
    let resources = saved.resource_snapshot().ok_or("resources")?.clone();
    assert_eq!(resources.ledger.material_budget, 791);
    assert_eq!(resources.ground.tick, 9);
    let template = template()?;
    let mut direct = crate::assembly::bootstrap_from_resource_hand_session(
        &saved,
        POLICY,
        physics()?,
        config()?,
    )?;
    let mut through_template = crate::assembly::bootstrap_from_template(&saved, &template)?;
    for candidate in [&direct, &through_template] {
        assert_eq!(candidate.gameplay().ground_tick(), 9);
        assert_eq!(
            candidate
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?
                .ok_or("resources")?
                .ground
                .tick,
            9
        );
        assert_eq!(
            candidate
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?,
            Some(resources.clone())
        );
        assert_eq!(
            candidate.gameplay().host().actor().map_err(show)?.inventory,
            &saved.actor().inventory
        );
        assert_eq!(
            candidate.gameplay().host().motion_snapshot(),
            saved.motion_snapshot()
        );
        assert_eq!(
            candidate.gameplay().host().cursor(),
            saved.cursor().cursor()
        );
    }
    while let Some(left) = direct.pop_output() {
        let right = through_template.pop_output().ok_or("missing output")?;
        assert_eq!(left.id(), right.id());
        assert_eq!(left.as_bytes(), right.as_bytes());
    }
    assert!(through_template.pop_output().is_none());
    for candidate in [direct, through_template] {
        let terminal =
            SessionCustody::from_motion_parts(candidate.into_session_parts().map_err(show)?, ID);
        assert_eq!(record(&terminal)?, before);
        assert_eq!(terminal.item_count(), 0);
    }
    assert_eq!(record(&saved)?, before);
    Ok(())
}

#[test]
fn missing_pair_wrong_profile_tools_and_ground_refuse_without_changing_borrowed_owner()
-> Result<(), String> {
    let original = fresh_record()?;
    for kind in 0..5 {
        let mut bad = original.clone();
        match kind {
            0 => bad.resources = None,
            1 => {
                bad.resources = None;
                bad.motions.clear();
            }
            2 => {
                bad.actors.entries[0].inventory[0] = Some(StoredStack {
                    item: 24,
                    count: 1,
                    wear: Some(StoredToolWear {
                        damage: 0,
                        maximum: 10,
                    }),
                });
                let resources = bad.resources.as_mut().ok_or("resources")?;
                resources.ledger.material_budget -= 8;
                resources.ledger.tool_budget = 1;
            }
            3 => {
                bad.actors.entries[0].inventory[0] = Some(StoredStack {
                    item: 23,
                    count: 7,
                    wear: None,
                });
                let resources = bad.resources.as_mut().ok_or("resources")?;
                resources.ground.revision = 1;
                resources.ground.next_id = 2;
                resources.ground.entries.push(StoredGroundItem {
                    id: 1,
                    position: BlockPos { x: 9, y: 1, z: 8 },
                    stack: StoredStack {
                        item: 23,
                        count: 1,
                        wear: None,
                    },
                    available_at: 0,
                });
            }
            _ => {
                bad.resources
                    .as_mut()
                    .ok_or("resources")?
                    .profile
                    .tool_durability = 11
            }
        }
        validate_playable_record(&bad, LIMITS).map_err(show)?;
        let saved = decoded(&bad)?;
        assert!(
            crate::assembly::bootstrap_from_resource_hand_session(
                &saved,
                POLICY,
                physics()?,
                config()?
            )
            .is_err()
        );
        assert!(crate::assembly::bootstrap_from_template(&saved, &template()?).is_err());
        assert_eq!(record(&saved)?, bad);
    }
    let saved = decoded(&original)?;
    assert!(crate::assembly::bootstrap_from_session(&saved, POLICY).is_err());
    assert!(crate::assembly::bootstrap_from_motion_session(&saved, POLICY, physics()?, 0).is_err());
    assert_eq!(record(&saved)?, original);
    // Valid raw custody can omit motion, but this native mode requires it.
    // Refusal must retain its resource snapshot rather than strip it.
    let mut parts = decoded(&original)?.into_parts();
    let resources = parts.resources.clone();
    parts.motion = None;
    let missing_motion = SessionCustody::from_motion_parts(parts, ID);
    assert!(
        crate::assembly::bootstrap_from_resource_hand_session(
            &missing_motion,
            POLICY,
            physics()?,
            config()?
        )
        .is_err()
    );
    assert!(crate::assembly::bootstrap_from_template(&missing_motion, &template()?).is_err());
    assert_eq!(missing_motion.resource_snapshot(), resources.as_ref());
    assert_eq!(missing_motion.motion_snapshot(), None);
    assert_eq!(
        missing_motion
            .editor()
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot(),
        &original.world
    );
    Ok(())
}

#[test]
fn fresh_checkpoint_requires_owned_resource_reservation_and_retains_failed_custody()
-> Result<(), String> {
    let root = Root::new()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let custody = fresh_custody()?;
    let before = record(&custody)?;
    let failure = store
        .checkpoint(custody, deadline())
        .err()
        .ok_or("resource checkpoint without reservation succeeded")?;
    assert_retained_failure(&root, failure, &before)?;
    let root = Root::new()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let (store, reservation) = store
        .prepare_bootstrap_reservation(&template()?)
        .map_err(show)?;
    assert!(reservation.is_none());
    assert_eq!(store.maximum_items, Some(8));
    assert_eq!(expected_hand(&store)?.ledger.material_budget, 791);
    root.no_checkpoint();
    Ok(())
}

#[test]
fn independent_budget_rejects_self_consistent_substitution_before_writing() -> Result<(), String> {
    let root = Root::new()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let (store, _) = store
        .prepare_bootstrap_reservation(&template()?)
        .map_err(show)?;
    let mut forged = fresh_record()?;
    forged
        .world
        .entries
        .push((LocalBlockPos { x: 10, y: 2, z: 8 }, BlockState(9)));
    forged.world.entries.sort_by_key(|entry| entry.0);
    forged
        .resources
        .as_mut()
        .ok_or("resources")?
        .ledger
        .material_budget += 1;
    // Full internal equations agree. Only the independent old authority rejects it.
    validate_playable_record(&forged, LIMITS).map_err(show)?;
    let custody = decoded(&forged)?;
    assert_eq!(custody.item_count(), 8);
    let failure = store
        .checkpoint(custody, deadline())
        .err()
        .ok_or("substituted budget accepted")?;
    assert_retained_failure(&root, failure, &forged)
}

#[test]
fn regressed_counters_clocks_identity_and_mode_cannot_replace_bound_saved_authority()
-> Result<(), String> {
    let mut original = exhausted_record()?;
    let removed = (LocalBlockPos { x: 11, y: 1, z: 6 }, BlockState(9));
    let index = original
        .world
        .entries
        .iter()
        .position(|entry| *entry == removed)
        .ok_or("missing yard target")?;
    original.world.entries.remove(index);
    original
        .resources
        .as_mut()
        .ok_or("resources")?
        .ledger
        .destroyed_material = 1;
    validate_playable_record(&original, LIMITS).map_err(show)?;
    for kind in 0..8 {
        let root = Root::new()?;
        let mut store = SessionStore::open(&root.path, None).map_err(show)?;
        store.resumed = Some(decoded(&original)?); // Synthetic decoded staging only.
        store.expected_resources = ResourceAuthority::from_snapshot(
            store
                .resumed
                .as_ref()
                .and_then(SessionCustody::resource_snapshot),
        );
        store.expected_identity = Some(ID);
        store.maximum_items = Some(0);
        let (store, reservation) = store
            .prepare_bootstrap_reservation(&template()?)
            .map_err(show)?;
        assert_eq!(
            reservation.ok_or("reservation")?.gameplay().ground_tick(),
            9
        );
        let mut candidate = original.clone();
        match kind {
            0 => {
                candidate
                    .resources
                    .as_mut()
                    .ok_or("resources")?
                    .ledger
                    .revision -= 1
            }
            1 => candidate.resources.as_mut().ok_or("resources")?.ground.tick -= 1,
            2 => {
                candidate
                    .resources
                    .as_mut()
                    .ok_or("resources")?
                    .ledger
                    .destroyed_material = 0;
                candidate.world.entries.push(removed);
                candidate.world.entries.sort_by_key(|entry| entry.0);
            }
            3 => {
                candidate
                    .resources
                    .as_mut()
                    .ok_or("resources")?
                    .ground
                    .revision += 1
            }
            4 => {
                candidate
                    .resources
                    .as_mut()
                    .ok_or("resources")?
                    .ground
                    .next_id += 1
            }
            5 => candidate.resources = None,
            6 => candidate.identities[0].key = [8; 16],
            _ => {
                candidate
                    .resources
                    .as_mut()
                    .ok_or("resources")?
                    .profile
                    .tool_durability += 1
            }
        }
        validate_playable_record(&candidate, LIMITS).map_err(show)?;
        let failure = store
            .checkpoint(decoded(&candidate)?, deadline())
            .err()
            .ok_or("changed authority accepted")?;
        assert_retained_failure(&root, failure, &candidate)?;
    }
    Ok(())
}

#[test]
fn unsupported_loaded_resources_cannot_be_erased_by_direct_legacy_checkpoint() -> Result<(), String>
{
    for tool in [false, true] {
        let root = Root::new()?;
        let mut unsupported = fresh_record()?;
        if tool {
            unsupported.actors.entries[0].inventory[0] = Some(StoredStack {
                item: 24,
                count: 1,
                wear: Some(StoredToolWear {
                    damage: 0,
                    maximum: 10,
                }),
            });
            let value = unsupported.resources.as_mut().ok_or("resources")?;
            value.ledger.material_budget -= 8;
            value.ledger.tool_budget = 1;
        } else {
            unsupported.actors.entries[0].inventory[0] = Some(StoredStack {
                item: 23,
                count: 7,
                wear: None,
            });
            let value = unsupported.resources.as_mut().ok_or("resources")?;
            value.ground.revision = 1;
            value.ground.next_id = 2;
            value.ground.entries.push(StoredGroundItem {
                id: 1,
                position: BlockPos { x: 9, y: 1, z: 8 },
                stack: StoredStack {
                    item: 23,
                    count: 1,
                    wear: None,
                },
                available_at: 0,
            });
        }
        let saved = decoded(&unsupported)?;
        let mut store = SessionStore::open(&root.path, None).map_err(show)?;
        store.expected_resources = ResourceAuthority::from_snapshot(saved.resource_snapshot());
        assert!(matches!(
            store.expected_resources,
            ResourceAuthority::Unsupported
        ));
        store.expected_identity = Some(ID);
        store.maximum_items = Some(saved.item_count());
        store.resumed = Some(saved);
        let mut legacy = unsupported.clone();
        legacy.resources = None;
        legacy.actors.entries[0].inventory.fill(None);
        // This valid empty legacy record also passes the old inventory count ceiling.
        validate_playable_record(&legacy, LIMITS).map_err(show)?;
        let failure = store
            .checkpoint(decoded(&legacy)?, deadline())
            .err()
            .ok_or("unsupported resource presence was erased")?;
        assert_eq!(
            record(
                failure
                    .owner
                    .as_ref()
                    .ok_or("owner")?
                    .resumed()
                    .ok_or("loaded custody")?
            )?,
            unsupported
        );
        assert_retained_failure(&root, failure, &legacy)?;
    }
    Ok(())
}

#[test]
fn fresh_hand_authority_refuses_legacy_template_rebinding_and_retains_fence() -> Result<(), String>
{
    let root = Root::new()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let hand = template()?;
    let before = hand.gameplay().host().resource_snapshot().map_err(show)?;
    let (store, _) = store.prepare_bootstrap_reservation(&hand).map_err(show)?;
    let (_, legacy) = crate::assembly::assemble()?;
    let failure = store
        .prepare_bootstrap_reservation(&legacy)
        .err()
        .ok_or("hand authority downgraded")?;
    assert_eq!(failure.error, CustodyStoreError::Projection);
    let owner = failure.owner.as_ref().ok_or("writer")?;
    assert!(owner.frozen);
    assert_eq!(expected_hand(owner)?.ledger.material_budget, 791);
    assert!(owner.resumed().is_none());
    assert_eq!(
        hand.gameplay().host().resource_snapshot().map_err(show)?,
        before
    );
    root.no_checkpoint();
    drop(failure);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    assert!(SessionStore::open(&root.path, None).is_err());
    Ok(())
}

#[test]
fn fresh_hand_authority_refuses_public_legacy_reservation_even_without_resumed_state()
-> Result<(), String> {
    let root = Root::new()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let (store, _) = store
        .prepare_bootstrap_reservation(&template()?)
        .map_err(show)?;
    assert!(store.resumed().is_none());
    let failure = store
        .prepare_reservation(POLICY)
        .err()
        .ok_or("public legacy reservation erased fresh hand authority")?;
    assert_eq!(failure.error, CustodyStoreError::Projection);
    let owner = failure.owner.as_ref().ok_or("lost owner")?;
    assert!(owner.frozen);
    assert_eq!(expected_hand(owner)?.ledger.material_budget, 791);
    assert_eq!(owner.maximum_items, Some(8));
    root.no_checkpoint();
    drop(failure);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    assert!(SessionStore::open(&root.path, None).is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_actual_v3_reopen_reservation_placement_and_checkpoint_keep_budget_identity_epoch()
-> Result<(), String> {
    let root = Root::new()?;
    let fresh_template = template()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let (store, _) = store
        .prepare_bootstrap_reservation(&fresh_template)
        .map_err(show)?;
    let custody =
        SessionCustody::from_motion_parts(fresh_template.into_session_parts().map_err(show)?, ID);
    let saved = store.checkpoint(custody, deadline()).map_err(show)?;
    assert_eq!(saved.generation, 1);
    drop(saved);
    let bytes = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
    assert_eq!(&bytes[13..18], b"ILPR\x05");
    let store = SessionStore::open(&root.path, Some(1)).map_err(show)?;
    let before = record(store.resumed().ok_or("saved")?)?;
    let (store, reservation) = store
        .prepare_bootstrap_reservation(&template()?)
        .map_err(show)?;
    let projected =
        crate::assembly::bootstrap_from_template(store.resumed().ok_or("saved")?, &template()?)?;
    assert_eq!(
        reservation.ok_or("reservation")?.staged_bytes(),
        projected.staged_bytes()
    );
    assert_eq!(record(store.resumed().ok_or("saved")?)?, before);
    let parts = projected.into_session_parts().map_err(show)?;
    let mut owner =
        SliceHost::restore_resource_mode(parts, context(), config()?, Some((physics()?, 0)))
            .map_err(show)?;
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    owner
        .prepare_resource_placement(ar, wr, BlockPos { x: 9, y: 1, z: 8 }, BlockState(2), 0)
        .map_err(show)?
        .commit();
    let custody =
        SessionCustody::from_motion_parts(owner.into_motion_session_parts().map_err(show)?, ID);
    assert_eq!(custody.item_count(), 7);
    let saved = store.checkpoint(custody, deadline()).map_err(show)?;
    assert_eq!(saved.generation, 2);
    drop(saved);
    let store = SessionStore::open(&root.path, Some(2)).map_err(show)?;
    let custody = store.resumed().ok_or("reopened")?;
    assert!(custody.matches_identity(&ID));
    assert_eq!(custody.item_count(), 7);
    assert_eq!(
        custody
            .editor()
            .block(BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(9)
    );
    assert_eq!(
        custody
            .resource_snapshot()
            .ok_or("resources")?
            .ledger
            .material_budget,
        791
    );
    assert_eq!(expected_hand(&store)?.ledger.material_budget, 791);
    assert_eq!(store.epoch(), Some(2));
    Ok(())
}

#[test]
fn completed_legacy_epoch_without_resumed_staging_cannot_mint_fresh_hand_authority()
-> Result<(), String> {
    let root = Root::new()?;
    let mut store = SessionStore::open(&root.path, None).map_err(show)?;
    // Exact policy state after a completed legacy save; the Unix test below
    // reaches it through actual disk publication rather than this private fixture.
    store.epoch = Some(1);
    store.expected_identity = Some(ID);
    store.maximum_items = Some(8);
    assert!(store.resumed().is_none());
    assert!(matches!(
        store.expected_resources,
        ResourceAuthority::Legacy
    ));
    let failure = store
        .prepare_bootstrap_reservation(&template()?)
        .err()
        .ok_or("completed legacy epoch was upgraded as fresh")?;
    assert_eq!(failure.error, CustodyStoreError::Projection);
    let owner = failure.owner.as_ref().ok_or("lost owner")?;
    assert!(owner.frozen);
    assert_eq!(owner.epoch(), Some(1));
    assert!(matches!(
        owner.expected_resources,
        ResourceAuthority::Legacy
    ));
    root.no_checkpoint();
    drop(failure);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_completed_legacy_checkpoint_owner_cannot_rebind_fresh_hand_budget() -> Result<(), String> {
    let root = Root::new()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let (_, legacy) = crate::assembly::assemble()?;
    let custody = SessionCustody::from_motion_parts(legacy.into_session_parts().map_err(show)?, ID);
    let before_record = record(&custody)?;
    let SavedSession {
        owner,
        custody,
        generation,
    } = store.checkpoint(custody, deadline()).map_err(show)?;
    assert_eq!(generation, 1);
    assert!(owner.resumed().is_none());
    let before_bytes = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
    let failure = owner
        .prepare_bootstrap_reservation(&template()?)
        .err()
        .ok_or("saved legacy owner minted new resource budget")?;
    assert_eq!(failure.error, CustodyStoreError::Projection);
    assert!(failure.owner.as_ref().ok_or("lost writer")?.frozen);
    assert_eq!(failure.owner.as_ref().ok_or("owner")?.epoch(), Some(1));
    assert_eq!(record(&custody)?, before_record);
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        before_bytes
    );
    assert!(!root.path.join("playable.ilpf.tmp").exists());
    assert!(SessionStore::open(&root.path, Some(1)).is_err());
    drop(failure);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_wrong_epoch_load_keeps_checkpoint_bytes_and_owned_writer_fence() -> Result<(), String> {
    let root = Root::new()?;
    let store = SessionStore::open(&root.path, None).map_err(show)?;
    let (store, _) = store
        .prepare_bootstrap_reservation(&template()?)
        .map_err(show)?;
    drop(
        store
            .checkpoint(fresh_custody()?, deadline())
            .map_err(show)?,
    );
    let before = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
    let failure = SessionStore::open(&root.path, Some(2))
        .err()
        .ok_or("wrong epoch loaded")?;
    assert_eq!(failure.error, CustodyStoreError::Load);
    assert!(failure.owner.is_some());
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        before
    );
    assert!(SessionStore::open(&root.path, Some(1)).is_err());
    assert!(!root.path.join("playable.ilpf.tmp").exists());
    Ok(())
}
