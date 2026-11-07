// Synthetic v2 stores only; no clock, authentication or live server.
fn shared_motion_policy(
    saved: &SharedAlphaRecordV2,
) -> Result<crate::fractional_survival::ControlledMiningPolicy, String> {
    use crate::fractional_survival::{
        ControlledBreakability, ControlledMiningCell, ControlledMiningPolicy,
    };
    use crate::survival_resources::SurvivalResourceProfile;
    use ironleaf_sim::crafting::{RecipeRules, SurvivalItems};
    let ids = saved.record.profile.items;
    let items = SurvivalItems {
        log: ItemId(ids[0]),
        planks: ItemId(ids[1]),
        stick: ItemId(ids[2]),
        table: ItemId(ids[3]),
        cobblestone: ItemId(ids[4]),
        wooden_pickaxe: ItemId(ids[5]),
        stone_pickaxe: ItemId(ids[6]),
    };
    let rules = RecipeRules::new(11, 19, 19).map_err(|e| format!("{e:?}"))?;
    let geometry = SurvivalResourceProfile::new(
        items,
        saved.record.profile.states,
        rules,
        saved.record.profile.stack_limit,
    )
    .map_err(|e| format!("{e:?}"))?;
    let cell = ControlledMiningCell::new(ControlledBreakability::Break, true, 2, 3, 0)
        .map_err(|e| format!("{e:?}"))?;
    ControlledMiningPolicy::new(geometry, [[cell; 4]; 5], 10, 40).map_err(|e| format!("{e:?}"))
}

#[test]
fn v2_pair_preflight_is_owner_bound_and_refuses_stale_or_incomplete_state() -> Result<(), String> {
    let root = temp_root()?;
    let other_root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let mut owner = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&root, saved.clone())?)
        .map_err(|_| "resume failed")?;
    let mut other = SharedAlphaOwner::resume_v2(bridge_v2_bundle(&other_root, saved.clone())?)
        .map_err(|_| "other resume failed")?;
    owner.restore_v2_motion(policy).map_err(|e| format!("{e:?}"))?;
    other.restore_v2_motion(policy).map_err(|e| format!("{e:?}"))?;
    let observation = owner.preflight_v2_pair().map_err(|e| format!("{e:?}"))?;
    owner.revalidate_v2_pair(&observation).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(other.revalidate_v2_pair(&observation), Err(shared_motion::SharedMotionRestoreError::Stale)));
    for index in 0..2 {
        owner.players[index].motion.flags ^= 2;
        assert!(owner.revalidate_v2_pair(&observation).is_err());
        owner.players[index].motion.flags ^= 2;
    }
    owner.ground.revision += 1;
    assert!(owner.revalidate_v2_pair(&observation).is_err());
    owner.ground.revision -= 1;
    let state = owner.v2_motion.as_mut().ok_or("missing state")?;
    state.world_revision += 1;
    assert!(owner.revalidate_v2_pair(&observation).is_err());
    let state = owner.v2_motion.as_mut().ok_or("missing state")?;
    state.world_revision -= 1;
    state.generation += 1;
    assert!(owner.revalidate_v2_pair(&observation).is_err());
    let state = owner.v2_motion.as_mut().ok_or("missing state")?;
    state.generation -= 1;
    let resident = state.residents[1].take();
    assert!(matches!(owner.preflight_v2_pair(), Err(shared_motion::SharedMotionRestoreError::Shape)));
    owner.v2_motion.as_mut().ok_or("missing state")?.residents[1] = resident;
    let state = owner.v2_motion.as_mut().ok_or("missing state")?;
    let original = state.residents[1].as_ref().ok_or("missing resident")?.player;
    let first_player = state.residents[0].as_ref().ok_or("missing resident")?.player;
    state.residents[1].as_mut().ok_or("missing resident")?.player = first_player;
    assert!(matches!(owner.preflight_v2_pair(), Err(shared_motion::SharedMotionRestoreError::Shape)));
    owner.v2_motion.as_mut().ok_or("missing state")?.residents[1].as_mut().ok_or("missing resident")?.player = original;
    let state = owner.v2_motion.as_mut().ok_or("missing state")?;
    let original_actor = state.residents[1].as_ref().ok_or("missing resident")?.actor;
    let first_actor = state.residents[0].as_ref().ok_or("missing resident")?.actor;
    state.residents[1].as_mut().ok_or("missing resident")?.actor = first_actor;
    assert!(matches!(owner.preflight_v2_pair(), Err(shared_motion::SharedMotionRestoreError::Shape)));
    owner.v2_motion.as_mut().ok_or("missing state")?.residents[1].as_mut().ok_or("missing resident")?.actor = original_actor;
    owner.revalidate_v2_pair(&observation).map_err(|e| format!("{e:?}"))?;
    assert!(owner.is_frozen());
    assert!(matches!(owner.prepare_checkpoint(), Err(SharedCheckpointError::Frozen)));
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    drop(owner);
    drop(other);
    remove_fixture(&root)?;
    remove_fixture(&other_root)
}

#[test]
fn v2_motion_restores_both_exact_snapshots_without_unfreezing() -> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let mut owner = SharedAlphaOwner::resume_v2(bundle).map_err(|_| "resume failed".to_owned())?;
    assert_eq!(owner.world.persisted_generation(), Some(owner.generation()));
    assert_eq!(
        owner.actors.persisted_generation(),
        Some(owner.generation())
    );
    // Synthetic corruption verifies exact live-vs-store comparison; it is
    // restored before testing the real same-bundle reconstruction.
    let original_flags = owner.players[1].motion.flags;
    owner.players[1].motion.flags ^= 2;
    assert!(matches!(
        owner.restore_v2_motion(policy),
        Err(shared_motion::SharedMotionRestoreError::Policy)
    ));
    assert!(owner.v2_motion.is_none());
    owner.players[1].motion.flags = original_flags;
    owner
        .restore_v2_motion(policy)
        .map_err(|e| format!("{e:?}"))?;
    let restored = owner.v2_motion.as_ref().ok_or("missing motion")?;
    assert_eq!(restored.generation, owner.generation());
    assert_eq!(restored.world_revision, owner.world.revision());
    assert_eq!(restored.ground_tick, saved.record.ground.tick);
    assert_eq!(restored.context.minimum_y, saved.policy.minimum_y);
    assert_eq!(restored.geometry, policy.profile());
    for resident in restored.residents.iter().flatten() {
        let tick = saved
            .resident_ticks
            .iter()
            .find(|tick| tick.identity == resident.player.0)
            .ok_or("tick")?;
        let expected = saved
            .record
            .playable
            .motions
            .iter()
            .find(|entry| entry.slot == tick.actor_slot)
            .ok_or("motion")?;
        assert_eq!(resident.motion.tick(), tick.tick);
        assert_eq!(
            crate::motion_checkpoint::capture_motion(
                tick.actor_slot,
                expected.revision,
                &resident.motion
            ),
            *expected
        );
        assert_eq!(resident.actor.slot(), tick.actor_slot as usize);
    }
    assert_eq!(restored.residents.iter().flatten().count(), 2);
    let player = owner.players[0].identity;
    let observed = owner
        .read_v2_motion_stamp(player)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(observed.actor_revision, owner.players[0].motion.revision);
    assert_eq!(observed.world_revision, owner.world.revision());
    assert_eq!(observed.stamp.tick, saved.resident_ticks[0].tick);
    let original_flags = owner.players[0].motion.flags;
    owner.players[0].motion.flags ^= 2;
    assert!(matches!(
        owner.read_v2_motion_stamp(player),
        Err(shared_motion::SharedMotionRestoreError::Stale)
    ));
    owner.players[0].motion.flags = original_flags;
    assert!(matches!(
        owner.restore_v2_motion(policy),
        Err(shared_motion::SharedMotionRestoreError::AlreadyRestored)
    ));
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    // Synthetic fault verifies that held admission never masks a B fault.
    owner.mode = OwnerMode::Faulted;
    assert!(owner.is_frozen());
    assert!(matches!(
        owner.read_v2_motion_stamp(player),
        Err(shared_motion::SharedMotionRestoreError::Stale)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn v2_motion_rejects_unmatched_grounding_without_partial_install() -> Result<(), String> {
    let root = temp_root()?;
    let mut saved = bridge_v2_fixture();
    saved.record.playable.motions[1].flags &= !1;
    let policy = shared_motion_policy(&saved)?;
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let mut owner = SharedAlphaOwner::resume_v2(bundle).map_err(|_| "resume failed".to_owned())?;
    let error = owner
        .restore_v2_motion(policy)
        .err()
        .ok_or("expected refusal")?;
    let shared_motion::SharedMotionRestoreError::Checkpoint(cause) = &error else {
        return Err(format!("unexpected refusal: {error:?}"));
    };
    let expected = format!("Checkpoint({cause:?})");
    let diagnostic = SharedV2MotionRestoreFailure(error);
    assert_eq!(diagnostic.category(), "checkpoint");
    assert!(format!("{diagnostic:?}").contains(&expected));
    assert!(owner.v2_motion.is_none());
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn v2_loading_issuer_is_paired_with_consumed_owner_and_stays_held() -> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let (owner, issuer) = match SharedAlphaOwner::resume_v2_loading(bundle, policy) {
        Ok(value) => value,
        Err(_) => return Err("V2 loading conversion refused".to_owned()),
    };
    assert_eq!(issuer.owner, owner.bindings.owner_identity());
    assert!(owner.is_frozen());
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    let _issuer = issuer;
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn v2_loading_issuers_remain_bound_to_distinct_actual_owners() -> Result<(), String> {
    let root_a = temp_root()?;
    let root_b = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let first_bundle = bridge_v2_bundle(&root_a, saved.clone())?;
    let second_bundle = bridge_v2_bundle(&root_b, saved)?;
    let (first, first_issuer) = SharedAlphaOwner::resume_v2_loading(first_bundle, policy)
        .map_err(|_| "first conversion refused")?;
    let (second, second_issuer) = SharedAlphaOwner::resume_v2_loading(second_bundle, policy)
        .map_err(|_| "second conversion refused")?;
    assert_eq!(first_issuer.owner, first.bindings.owner_identity());
    assert_eq!(second_issuer.owner, second.bindings.owner_identity());
    assert_ne!(first_issuer.owner, second.bindings.owner_identity());
    assert_ne!(second_issuer.owner, first.bindings.owner_identity());
    let _issuers = (first_issuer, second_issuer);
    drop(first);
    drop(second);
    remove_fixture(&root_a)?;
    remove_fixture(&root_b)
}

#[test]
fn v2_loading_restore_failure_retains_actual_owner() -> Result<(), String> {
    let root = temp_root()?;
    let mut saved = bridge_v2_fixture();
    saved.record.playable.motions[1].flags &= !1;
    let policy = shared_motion_policy(&saved)?;
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let failure = match SharedAlphaOwner::resume_v2_loading(bundle, policy) {
        Ok(_) => return Err("invalid grounding accepted".to_owned()),
        Err(failure) => failure,
    };
    match failure {
        shared_model_api::SharedV2LoadingStartFailure::Restore { owner, error } => {
            assert!(matches!(
                error.0,
                shared_motion::SharedMotionRestoreError::Checkpoint(_)
            ));
            assert_eq!(owner.retained_v2_record(), Some(&saved));
            assert!(owner.is_frozen());
            assert!(owner.v2_motion.is_none());
            drop(owner);
        }
        _ => return Err("wrong failure stage".to_owned()),
    }
    remove_fixture(&root)
}

#[test]
fn v2_loading_store_observation_failure_retains_actual_owner() -> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let target = root.join("shared-alpha.ilxf");
    let backup = root.join("synthetic-original");
    fs::rename(&target, &backup).map_err(|e| format!("{e:?}"))?;
    let failure = match SharedAlphaOwner::resume_v2_loading(bundle, policy) {
        Ok(_) => return Err("missing checkpoint accepted".to_owned()),
        Err(failure) => failure,
    };
    match failure {
        shared_model_api::SharedV2LoadingStartFailure::Store { owner, error: _ } => {
            assert_eq!(owner.retained_v2_record(), Some(&saved));
            assert!(owner.is_frozen());
            assert!(owner.v2_motion.is_some());
            assert!(root.join(".ironleaf-writer.lock").is_file());
            drop(owner);
        }
        _ => return Err("wrong failure stage".to_owned()),
    }
    fs::rename(&backup, &target).map_err(|e| format!("{e:?}"))?;
    remove_fixture(&root)
}

#[test]
fn v2_structural_association_uses_exact_issuer_and_drop_keeps_owner_unchanged() -> Result<(), String>
{
    let first_root = temp_root()?;
    let second_root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let first_bundle = bridge_v2_bundle(&first_root, saved.clone())?;
    let second_bundle = bridge_v2_bundle(&second_root, saved)?;
    let (mut owner, issuer) = SharedAlphaOwner::resume_v2_loading(first_bundle, policy)
        .map_err(|_| "first conversion refused")?;
    let (other, other_issuer) = SharedAlphaOwner::resume_v2_loading(second_bundle, policy)
        .map_err(|_| "second conversion refused")?;
    let first = owner.players[0].identity;
    let second = owner.players[1].identity;
    assert!(matches!(
        owner.prepare_v2_association(&other_issuer, first, 1),
        Err(AssociationError::Stale)
    ));
    {
        let _pending = owner
            .prepare_v2_association(&issuer, first, 1)
            .map_err(|e| format!("{e:?}"))?;
    }
    assert!(owner.bindings.lookup(first).is_none());
    assert!(owner.players[0].association.is_none());
    assert!(owner.is_frozen());
    let handle = owner
        .prepare_v2_association(&issuer, first, 1)
        .map_err(|e| format!("{e:?}"))?
        .commit()
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_v2_association(&issuer, second, 1),
        Err(AssociationError::EntityIdentity)
    ));
    assert!(matches!(
        owner.check_association(&handle),
        Err(AssociationError::Frozen)
    ));
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    let stale = handle.duplicate_for_stale_test();
    let mut custody = Some(handle);
    assert!(matches!(
        owner.rollback_v2_unpublished(&other_issuer, &mut custody),
        Err(AssociationError::Stale)
    ));
    assert!(custody.is_some());
    assert!(owner.bindings.lookup(first).is_some());
    let target = first_root.join("shared-alpha.ilxf");
    let backup = first_root.join("synthetic-original");
    fs::rename(&target, &backup).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.rollback_v2_unpublished(&issuer, &mut custody),
        Err(AssociationError::Stale)
    ));
    assert!(custody.is_some());
    assert!(owner.bindings.lookup(first).is_some());
    fs::rename(&backup, &target).map_err(|e| format!("{e:?}"))?;
    owner
        .rollback_v2_unpublished(&issuer, &mut custody)
        .map_err(|e| format!("{e:?}"))?;
    assert!(custody.is_none());
    assert!(owner.bindings.lookup(first).is_none());
    assert!(owner.players[0].association.is_none());
    let mut stale_custody = Some(stale);
    assert!(matches!(
        owner.rollback_v2_unpublished(&issuer, &mut stale_custody),
        Err(AssociationError::Stale)
    ));
    assert!(stale_custody.is_some());
    let _custody = (issuer, other_issuer, stale_custody);
    drop(owner);
    drop(other);
    remove_fixture(&first_root)?;
    remove_fixture(&second_root)
}

#[test]
fn v2_structural_association_rechecks_actual_store_before_commit() -> Result<(), String> {
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let bundle = bridge_v2_bundle(&root, saved.clone())?;
    let (mut owner, issuer) =
        SharedAlphaOwner::resume_v2_loading(bundle, policy).map_err(|_| "conversion refused")?;
    let player = owner.players[0].identity;
    let pending = owner
        .prepare_v2_association(&issuer, player, 1)
        .map_err(|e| format!("{e:?}"))?;
    let target = root.join("shared-alpha.ilxf");
    let backup = root.join("synthetic-original");
    fs::rename(&target, &backup).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(pending.commit(), Err(AssociationError::Stale)));
    assert!(owner.bindings.lookup(player).is_none());
    assert!(owner.players[0].association.is_none());
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    let _issuer = issuer;
    drop(owner);
    fs::rename(&backup, &target).map_err(|e| format!("{e:?}"))?;
    remove_fixture(&root)
}

#[test]
fn v2_loading_peer_permit_validates_real_owner_and_unpublished_rollback() -> Result<(), String> {
    use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};
    let first_root = temp_root()?;
    let second_root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let (mut owner, issuer) =
        SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&first_root, saved.clone())?, policy)
            .map_err(|_| "first conversion")?;
    let (mut other, other_issuer) =
        SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&second_root, saved.clone())?, policy)
            .map_err(|_| "second conversion")?;
    let player = owner.players[1].identity;
    let other_player = owner.players[0].identity;
    let declaration = || {
        SharedResidentDeclaration::new(
            player,
            3,
            [201, 202, 203, 204, 205, 206, 207],
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
    };
    let declaration = declaration();
    let original = &declaration as *const SharedResidentDeclaration;
    assert!(matches!(
        owner.reserve_v2_loading_peer_borrowed(&other_issuer, &declaration),
        Err(SharedOperationError::WrongOwner)
    ));
    assert!(std::ptr::eq(original, &declaration));
    assert!(owner.players[1].peer.is_none());
    let permit = owner
        .reserve_v2_loading_peer_borrowed(&issuer, &declaration)
        .map_err(|e| format!("{e:?}"))?;
    owner
        .validate_v2_loading_permit(&permit)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        owner
            .v2_loading_matches_player(&permit, player)
            .map_err(|e| format!("{e:?}"))?,
        SharedV2IdentityComparison::Match
    );
    assert_eq!(
        owner
            .v2_loading_matches_player(&permit, other_player)
            .map_err(|e| format!("{e:?}"))?,
        SharedV2IdentityComparison::Mismatch
    );
    assert!(matches!(
        other.validate_v2_loading_permit(&permit),
        Err(SharedOperationError::WrongOwner)
    ));
    assert!(matches!(
        other.prepare_v2_loading_guard(&permit),
        Err(SharedOperationError::WrongOwner)
    ));
    let expected = owner
        .read_v2_motion_stamp(player)
        .map_err(|e| format!("{e:?}"))?;
    let before = owner.players[1]
        .peer
        .as_ref()
        .ok_or("missing peer")?
        .initial_loading_packets()
        .ok_or("missing initial heads")?;
    {
        let guard = owner
            .prepare_v2_loading_guard(&permit)
            .map_err(|e| format!("{e:?}"))?;
        let facts = guard.facts().map_err(|e| format!("{e:?}"))?;
        assert_eq!(facts.world(), &saved.record.playable.world);
        assert_eq!(facts.entity_id(), 3);
        assert_eq!(facts.join_seed(), saved.policy.join_seed);
        assert_eq!(facts.minimum_y(), saved.policy.minimum_y);
        assert_eq!(facts.height(), saved.policy.height);
        assert_eq!(guard.motion(), &expected.stamp);
        assert_eq!(guard.actor_revision(), expected.actor_revision);
        assert_eq!(guard.world_revision(), expected.world_revision);
        assert_eq!(guard.root_generation(), 1);
        assert_eq!(guard.packet_count(), before.len());
        let lengths = guard.packet_lengths();
        for (index, packet) in before.as_slice().iter().enumerate() {
            assert_eq!(lengths[index], packet.bytes().len());
        }
        let frames = guard.prepare_frames().map_err(|e| format!("{e:?}"))?;
        assert_eq!(frames.frame_count(), before.len());
        for (index, packet) in before.as_slice().iter().enumerate() {
            let bytes = frames.frame(index).ok_or("missing frame")?;
            let decoded = ironleaf_wire::frame::decode_uncompressed(
                bytes,
                ironleaf_wire::frame::FrameLimits {
                    maximum_body_bytes: 517,
                    maximum_length_prefix_bytes: 5,
                },
            )
            .map_err(|e| format!("{e:?}"))?
            .ok_or("incomplete frame")?;
            assert_eq!(decoded.consumed, bytes.len());
            assert_eq!(decoded.id, packet.id());
            assert_eq!(decoded.payload, packet.bytes());
            assert_eq!(frames.frame_lengths()[index], bytes.len());
        }
        assert!(frames.frame(before.len()).is_none());
    }
    let after = owner.players[1]
        .peer
        .as_ref()
        .ok_or("missing peer")?
        .initial_loading_packets()
        .ok_or("heads changed")?;
    assert_eq!(before.len(), after.len());
    for (left, right) in before.as_slice().iter().zip(after.as_slice()) {
        assert_eq!(left.id(), right.id());
        assert_eq!(left.bytes(), right.bytes());
    }
    assert!(owner.players[1].native_output.is_none());
    assert!(owner.players[1].loading_reservation.is_none());
    // Synthetic tamper verifies stale live motion is rejected, without claiming
    // any actual gameplay transition or client identity.
    owner.players[1].motion.flags ^= 2;
    assert!(owner.validate_v2_loading_permit(&permit).is_err());
    assert!(matches!(
        owner.prepare_v2_loading_guard(&permit),
        Err(SharedOperationError::Association(_))
    ));
    owner.players[1].motion.flags ^= 2;
    let stale = permit.duplicate_for_stale_test();
    let mut custody = Some(permit);
    assert!(
        owner
            .rollback_v2_loading_peer(&other_issuer, &mut custody)
            .is_err()
    );
    assert!(custody.is_some());
    assert!(owner.players[1].peer.is_some());
    owner
        .rollback_v2_loading_peer(&issuer, &mut custody)
        .map_err(|e| format!("{e:?}"))?;
    assert!(custody.is_none());
    assert!(owner.players[1].peer.is_none());
    assert!(owner.bindings.lookup(player).is_none());
    assert!(matches!(
        owner.validate_v2_loading_permit(&stale),
        Err(SharedOperationError::Stale)
    ));
    assert!(owner.is_frozen());
    let _issuers = (issuer, other_issuer, stale);
    drop(owner);
    drop(other);
    remove_fixture(&first_root)?;
    remove_fixture(&second_root)
}

#[test]
fn v2_loading_handle_drop_retains_owner_permit_and_fence() -> Result<(), String> {
    use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};
    let root = temp_root()?;
    let saved = bridge_v2_fixture();
    let policy = shared_motion_policy(&saved)?;
    let (mut owner, issuer) =
        SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&root, saved)?, policy)
            .map_err(|_| "conversion")?;
    let player = owner.players[1].identity;
    let declaration = || {
        SharedResidentDeclaration::new(
            player,
            3,
            [201, 202, 203, 204, 205, 206, 207],
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
    };
    assert!(!owner.has_retained_v2_loading_custody());
    {
        let _handle = owner
            .reserve_v2_loading_peer(&issuer, declaration())
            .map_err(|e| format!("{e:?}"))?;
    }
    assert!(owner.has_retained_v2_loading_custody());
    assert!(owner.players[1].v2_loading_permit.is_some());
    assert!(owner.players[1].peer.is_some());
    assert!(owner.bindings.lookup(player).is_some());
    assert!(matches!(
        owner.reserve_v2_loading_peer(&issuer, declaration()),
        Err(SharedOperationError::Busy)
    ));
    assert!(owner.is_frozen());
    let _issuer = issuer;
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn v2_cutover_hold_retains_both_peer_mutation_gates() -> Result<(), String> {
    use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};
    let first_root = temp_root()?;
    let second_root = temp_root()?;
    let mut saved = bridge_v2_fixture();
    // This test needs two ordinary loading peers. The shared fixture has a
    // retained table for resident one, which correctly refuses that path.
    // Move its actual stack into an empty inventory slot before initialization,
    // preserving the synthetic record's material rather than clearing it.
    let before_total: u32 = saved
        .record
        .table
        .iter()
        .flatten()
        .map(|stack| stack.count)
        .sum::<u32>()
        + saved
            .record
            .playable
            .actors
            .entries
            .iter()
            .flat_map(|actor| actor.inventory.iter().flatten())
            .map(|stack| stack.count)
            .sum::<u32>();
    assert_eq!(saved.record.table_owner, Some([1; 16]));
    let table_stack = saved.record.table[0].take().ok_or("missing table stack")?;
    assert_eq!(table_stack, stack(102, 2));
    let inventory = &mut saved.record.playable.actors.entries[0].inventory;
    if inventory[9].is_some() {
        return Err("fixture destination occupied".to_owned());
    }
    inventory[9] = Some(table_stack);
    saved.record.table_owner = None;
    assert!(saved.record.table.iter().all(Option::is_none));
    assert_eq!(
        saved.record.playable.actors.entries[0].inventory[9],
        Some(table_stack)
    );
    let after_total: u32 = saved
        .record
        .table
        .iter()
        .flatten()
        .map(|stack| stack.count)
        .sum::<u32>()
        + saved
            .record
            .playable
            .actors
            .entries
            .iter()
            .flat_map(|actor| actor.inventory.iter().flatten())
            .map(|stack| stack.count)
            .sum::<u32>();
    assert_eq!(after_total, before_total);
    let policy = shared_motion_policy(&saved)?;
    let (mut owner, issuer) =
        SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&first_root, saved.clone())?, policy)
            .map_err(|_| "first conversion")?;
    let (mut other, other_issuer) =
        SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&second_root, saved.clone())?, policy)
            .map_err(|_| "second conversion")?;
    let first = owner.players[0].identity;
    let second = owner.players[1].identity;
    let declaration = |player, entity| {
        SharedResidentDeclaration::new(
            player,
            entity,
            [201, 202, 203, 204, 205, 206, 207],
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
    };
    let first_handle = owner
        .reserve_v2_loading_peer_borrowed(&issuer, &declaration(first, 3))
        .map_err(|e| format!("{e:?}"))?;
    let second_handle = owner
        .reserve_v2_loading_peer_borrowed(&issuer, &declaration(second, 4))
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        other.install_v2_cutover_hold(&first_handle),
        Err(SharedOperationError::WrongOwner)
    ));
    assert!(!other.has_v2_cutover_hold());
    owner.players[0].motion.flags ^= 2;
    assert!(owner.install_v2_cutover_hold(&first_handle).is_err());
    assert!(!owner.has_v2_cutover_hold());
    owner.players[0].motion.flags ^= 2;
    owner
        .install_v2_cutover_hold(&first_handle)
        .map_err(|e| format!("{e:?}"))?;
    assert!(owner.has_v2_cutover_hold());
    let pair = owner.preflight_v2_pair().map_err(|e| format!("{e:?}"))?;
    owner.revalidate_v2_pair(&pair).map_err(|e| format!("{e:?}"))?;
    assert!(owner.has_v2_cutover_hold());
    // Neither a failed frame preparation nor dropping a successfully prepared
    // combined value settles the model-local hold.
    {
        let mut guard = owner
            .prepare_v2_loading_guard(&first_handle)
            .map_err(|e| format!("{e:?}"))?;
        let packet_count = guard.packet_count();
        let packet_lengths = guard.packet_lengths();
        let motion = *guard.motion();
        assert!(matches!(
            guard.prepare_combined_with_limits_for_test(ironleaf_wire::frame::FrameLimits {
                maximum_body_bytes: 0,
                maximum_length_prefix_bytes: 5,
            }),
            Err(PreparedV2CombinedError::Frame(ironleaf_wire::WireError::LimitExceeded))
        ));
        {
            let prepared = guard
                .prepare_initial_combined()
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(prepared.frames_for_test().len(), packet_count);
            assert_eq!(prepared.candidate_for_test().motion_stamp(), Some(motion));
        }
        assert_eq!(guard.packet_count(), packet_count);
        assert_eq!(guard.packet_lengths(), packet_lengths);
        assert_eq!(*guard.motion(), motion);
    }
    assert!(owner.has_v2_cutover_hold());
    assert!(owner.has_retained_v2_loading_custody());
    assert!(matches!(
        owner.prepare_v2_association(&issuer, first, 5),
        Err(AssociationError::ResidentUnavailable)
    ));
    assert!(matches!(
        owner.install_v2_cutover_hold(&first_handle),
        Err(SharedOperationError::Busy)
    ));
    assert_eq!(
        owner
            .v2_loading_matches_player(&first_handle, first)
            .map_err(|e| format!("{e:?}"))?,
        SharedV2IdentityComparison::Match
    );
    assert_eq!(
        owner
            .v2_loading_matches_player(&second_handle, second)
            .map_err(|e| format!("{e:?}"))?,
        SharedV2IdentityComparison::Match
    );
    assert!(owner.prepare_v2_loading_guard(&first_handle).is_ok());
    assert!(owner.prepare_v2_loading_guard(&second_handle).is_err());
    let mut first_custody = Some(first_handle);
    let mut second_custody = Some(second_handle);
    assert!(matches!(
        owner.reserve_v2_loading_peer_borrowed(&other_issuer, &declaration(first, 5)),
        Err(SharedOperationError::WrongOwner)
    ));
    assert!(matches!(
        owner.rollback_v2_loading_peer(&other_issuer, &mut first_custody),
        Err(SharedOperationError::Association(AssociationError::Stale))
    ));
    assert!(first_custody.is_some());
    owner.mode = OwnerMode::Faulted;
    assert!(matches!(
        owner.rollback_v2_loading_peer(&issuer, &mut first_custody),
        Err(SharedOperationError::Association(AssociationError::Stale))
    ));
    assert!(first_custody.is_some());
    owner.mode = OwnerMode::V2AdvancementHeld;
    assert!(matches!(
        owner.rollback_v2_loading_peer(&issuer, &mut first_custody),
        Err(SharedOperationError::Busy)
    ));
    assert!(matches!(
        owner.rollback_v2_loading_peer(&issuer, &mut second_custody),
        Err(SharedOperationError::Busy)
    ));
    assert!(first_custody.is_some() && second_custody.is_some());
    assert!(matches!(
        owner.reserve_v2_loading_peer_borrowed(&issuer, &declaration(first, 5)),
        Err(SharedOperationError::Busy)
    ));
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::Frozen)
    ));
    assert!(
        owner
            .players
            .iter()
            .all(|player| player.peer.is_some() && player.v2_loading_permit.is_some())
    );
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    // Dropping an external handle cannot remove the model-owned hold or permit.
    let _ = first_custody.take();
    assert!(owner.has_v2_cutover_hold() && owner.has_retained_v2_loading_custody());
    drop(owner);
    drop(other);
    // Neither owner has a retirement receipt. Retain both synthetic stores and
    // their markers in the CI-owned isolated TMPDIR; dropping is not retirement.
    Ok(())
}

#[test]
fn v2_initial_session_look_follows_exact_association_and_rollback() -> Result<(), String> {
    use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};
    let first_root = temp_root()?;
    let other_root = temp_root()?;
    let mut saved = bridge_v2_fixture();
    // Preserve the fixture's real material while making both residents eligible
    // for the ordinary (non-recovery) loading path.
    let table_stack = saved.record.table[0].take().ok_or("missing table stack")?;
    assert_eq!(table_stack, stack(102, 2));
    let inventory = &mut saved.record.playable.actors.entries[0].inventory;
    if inventory[9].is_some() {
        return Err("fixture destination occupied".into());
    }
    inventory[9] = Some(table_stack);
    saved.record.table_owner = None;
    assert!(saved.record.table.iter().all(Option::is_none));
    let policy = shared_motion_policy(&saved)?;
    let (mut owner, issuer) =
        SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&first_root, saved.clone())?, policy)
            .map_err(|_| "first conversion")?;
    let (mut other, _) =
        SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&other_root, saved.clone())?, policy)
            .map_err(|_| "other conversion")?;
    let first = owner.players[0].identity;
    let second = owner.players[1].identity;
    let declaration = |player, entity| {
        SharedResidentDeclaration::new(
            player,
            entity,
            [201, 202, 203, 204, 205, 206, 207],
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
    };
    let first_handle = owner
        .reserve_v2_loading_peer_borrowed(&issuer, &declaration(first, 3))
        .map_err(|e| format!("{e:?}"))?;
    let stale = first_handle.duplicate_for_stale_test();
    let second_handle = owner
        .reserve_v2_loading_peer_borrowed(&issuer, &declaration(second, 4))
        .map_err(|e| format!("{e:?}"))?;
    {
        let mut guard = owner
            .prepare_v2_loading_guard(&first_handle)
            .map_err(|e| format!("{e:?}"))?;
        let before_frames: Vec<Vec<u8>> = {
            let heads = guard.prepare_frames().map_err(|e| format!("{e:?}"))?;
            (0..heads.frame_count())
                .map(|index| {
                    heads
                        .frame(index)
                        .map(<[u8]>::to_vec)
                        .ok_or("missing frame")
                })
                .collect::<Result<_, _>>()?
        };
        let before_count = guard.packet_count();
        let before_lengths = guard.packet_lengths();
        let before = *guard.motion();
        let actor_revision = guard.actor_revision();
        let world_revision = guard.world_revision();
        {
            let prepared = guard
                .prepare_initial_correction()
                .map_err(|e| format!("{e:?}"))?;
            let candidate = prepared.candidate_for_test();
            assert_eq!(candidate.motion_stamp(), Some(before));
            assert_eq!(candidate.rotation(), [0.0; 2]);
            assert_eq!(candidate.actor_revision(), actor_revision);
            assert_eq!(candidate.world_revision(), world_revision);
            assert_eq!(candidate.id(), 1);
        }
        assert!(
            guard
                .prepare_combined_with_limits_for_test(ironleaf_wire::frame::FrameLimits {
                    maximum_body_bytes: 0,
                    maximum_length_prefix_bytes: 5,
                })
                .is_err()
        );
        {
            let combined = guard
                .prepare_initial_combined()
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(combined.frames_for_test(), before_frames.as_slice());
            let candidate = combined.candidate_for_test();
            assert_eq!(candidate.motion_stamp(), Some(before));
            assert_eq!(candidate.rotation(), [0.0; 2]);
            assert_eq!(candidate.actor_revision(), actor_revision);
            assert_eq!(candidate.world_revision(), world_revision);
            assert_eq!(candidate.id(), 1);
        }
        assert_eq!(guard.packet_count(), before_count);
        assert_eq!(guard.packet_lengths(), before_lengths);
        assert_eq!(*guard.motion(), before);
        assert_eq!(guard.actor_revision(), actor_revision);
        assert_eq!(guard.world_revision(), world_revision);
        let _again = guard
            .prepare_initial_correction()
            .map_err(|e| format!("{e:?}"))?;
    }
    assert_eq!(
        owner
            .prepare_v2_loading_guard(&first_handle)
            .map_err(|e| format!("{e:?}"))?
            .initial_session_look(),
        [0.0; 2]
    );
    assert_eq!(
        owner
            .prepare_v2_loading_guard(&second_handle)
            .map_err(|e| format!("{e:?}"))?
            .initial_session_look(),
        [0.0; 2]
    );
    {
        let mut second_guard = owner
            .prepare_v2_loading_guard(&second_handle)
            .map_err(|e| format!("{e:?}"))?;
        {
            let combined = second_guard
                .prepare_initial_combined()
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(combined.candidate_for_test().id(), 1);
            assert!(!combined.frames_for_test().is_empty());
        }
        let prepared = second_guard
            .prepare_initial_correction()
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(prepared.candidate_for_test().id(), 1);
    }
    assert!(matches!(
        other.prepare_v2_loading_guard(&first_handle),
        Err(SharedOperationError::WrongOwner)
    ));
    let mut first_custody = Some(first_handle);
    owner
        .rollback_v2_loading_peer(&issuer, &mut first_custody)
        .map_err(|e| format!("{e:?}"))?;
    assert!(first_custody.is_none());
    assert!(owner.prepare_v2_loading_guard(&stale).is_err());
    assert_eq!(
        owner
            .prepare_v2_loading_guard(&second_handle)
            .map_err(|e| format!("{e:?}"))?
            .initial_session_look(),
        [0.0; 2]
    );
    let next = owner
        .reserve_v2_loading_peer_borrowed(&issuer, &declaration(first, 5))
        .map_err(|e| format!("{e:?}"))?;
    assert!(owner.prepare_v2_loading_guard(&stale).is_err());
    assert_eq!(
        owner
            .prepare_v2_loading_guard(&next)
            .map_err(|e| format!("{e:?}"))?
            .initial_session_look(),
        [0.0; 2]
    );
    {
        let mut replacement_guard = owner
            .prepare_v2_loading_guard(&next)
            .map_err(|e| format!("{e:?}"))?;
        let prepared = replacement_guard
            .prepare_initial_correction()
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(prepared.candidate_for_test().id(), 1);
    }
    assert_eq!(owner.retained_v2_record(), Some(&saved));
    // Keep both fixture roots and reconciliation markers; no store retirement
    // or filesystem cleanup is inferred from dropping either owner.
    Ok(())
}
