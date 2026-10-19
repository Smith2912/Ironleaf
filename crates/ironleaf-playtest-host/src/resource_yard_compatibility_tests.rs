//! Original explicit-policy simulations. Unix cases require real checkpoint
//! barriers; other cases do not claim filesystem durability or authentication.
use super::*;
use crate::yard_policy::YardPolicy;
use ironleaf_sim::{
    ground_locomotion::GroundControls,
    inventory::{ClickButton, InventoryAction},
};

fn explicit_yard(policy: YardPolicy) -> Result<CandidateBootstrap, String> {
    crate::assembly::assemble_resource_yard_with_policy(
        POLICY,
        crate::assembly::resource_yard_motion_profile()?,
        policy,
    )
    .map(|(_, b)| b)
}
fn capacity(policy: YardPolicy) -> u32 {
    match policy {
        YardPolicy::Legacy8 => 8,
        YardPolicy::Material64 => 64,
    }
}
fn encoded(value: &SessionCustody) -> Result<Vec<u8>, String> {
    ironleaf_storage::playable::encode_playable_record(&record(value)?, LIMITS).map_err(show)
}
fn bound_capacity(owner: &SessionStore) -> Result<u32, String> {
    match owner.expected_resources {
        ResourceAuthority::Tool(boundary) => Ok(boundary.ledger.profile.resource_stack_limit()),
        _ => Err("tool boundary missing".into()),
    }
}
fn assert_writer_fence(root: &Root) {
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    assert!(matches!(
        ironleaf_storage::host::HostStore::open(
            &root.path,
            ironleaf_storage::RecordLimits {
                maximum_bytes: 65536,
                maximum_entries: 1024
            }
        ),
        Err(ironleaf_storage::host::HostError::AlreadyLocked)
    ));
}
fn payload(b: &mut CandidateBootstrap, value: ServerboundGameplay) -> Result<(), String> {
    let bytes = gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    b.trusted_payload(value.id(), bytes.as_bytes())
        .map_err(show)?;
    while b.pop_output().is_some() {}
    Ok(())
}
// Changes are earned through the real original owner: one tool harvest, item
// transfers and one jump step. No saved count/counter or ledger is rewritten.
fn changed_legacy_custody() -> Result<SessionCustody, String> {
    let mut b = explicit_yard(YardPolicy::Legacy8)?;
    ready_bootstrap(&mut b)?;
    payload(&mut b, ServerboundGameplay::SelectedSlot(1))?;
    payload(&mut b, action(0, 1)?)?;
    for _ in 0..10 {
        b.tick().map_err(show)?;
        while b.pop_output().is_some() {}
    }
    payload(&mut b, action(3, 2)?)?;
    let tick = b.gameplay().host().motion_tick().ok_or("tick")?;
    let config = crate::assembly::resource_yard_config_for(YardPolicy::Legacy8)?;
    let parts = b.into_session_parts().map_err(show)?;
    let mut host = SliceHost::restore_resource_mode(
        parts,
        context(),
        config,
        Some((crate::assembly::resource_yard_motion_profile()?, tick)),
    )
    .map_err(show)?;
    for (slot, button) in [
        (0, ClickButton::Right),
        (40, ClickButton::Right),
        (36, ClickButton::Right),
        (9, ClickButton::Right),
    ] {
        host.prepare_inventory(InventoryAction::Click { slot, button })
            .map_err(show)?
            .commit();
    }
    host.prepare_motion_controls(GroundControls {
        jump_requested: true,
        ..GroundControls::default()
    })
    .map_err(show)?
    .commit();
    let ar = host.actor().map_err(show)?.revision;
    let wr = host.editor().revision();
    host.prepare_motion_step(ar, wr, tick + 1, [0.0; 2], 256)
        .map_err(show)?
        .commit();
    let saved =
        SessionCustody::from_motion_parts(host.into_motion_session_parts().map_err(show)?, ID);
    assert_eq!(saved.actor().inventory.max_count(), 8);
    assert_eq!(saved.cursor().cursor().map(|s| s.count()), Some(1));
    assert_eq!(
        saved.actor().inventory.slots()[40].map(|s| s.count()),
        Some(1)
    );
    assert_eq!(
        saved.actor().inventory.slots()[36].map(|s| s.count()),
        Some(1)
    );
    let resources = saved.resource_snapshot().ok_or("resources")?;
    assert_eq!(resources.ledger.material_budget, 791);
    assert_eq!(resources.ledger.spent_wear, 1);
    assert_eq!(resources.ground.entries.len(), 1);
    assert_eq!(resources.ground.tick, 11);
    assert!(!saved.motion_snapshot().ok_or("motion")?.grounded);
    Ok(saved)
}

#[test]
fn explicit_legacy_projection_keeps_all_roles_wear_drop_clock_and_borrowed_record()
-> Result<(), String> {
    let saved = decoded(&record(&changed_legacy_custody()?)?)?;
    let before = encoded(&saved)?;
    let template = explicit_yard(YardPolicy::Legacy8)?;
    let reserved = crate::assembly::bootstrap_from_template(&saved, &template)?;
    let projected = custody(reserved)?;
    assert_eq!(encoded(&projected)?, before);
    assert_eq!(encoded(&saved)?, before);
    assert!(
        crate::assembly::bootstrap_from_template(&saved, &explicit_yard(YardPolicy::Material64)?)
            .is_err()
    );
    assert_eq!(encoded(&saved)?, before);
    assert_eq!(saved.actor().inventory.max_count(), 8);
    Ok(())
}

#[test]
fn fresh_binding_and_checkpoint_can_never_exchange_known_tool_profiles() -> Result<(), String> {
    for (selected, other) in [
        (YardPolicy::Legacy8, YardPolicy::Material64),
        (YardPolicy::Material64, YardPolicy::Legacy8),
    ] {
        let root = Root::new()?;
        let template = explicit_yard(selected)?;
        let (store, none) = SessionStore::open(&root.path, None)
            .map_err(show)?
            .prepare_bootstrap_reservation(&template)
            .map_err(show)?;
        assert!(none.is_none());
        let (store, none) = store
            .prepare_bootstrap_reservation(&template)
            .map_err(show)?;
        assert!(none.is_none());
        assert_eq!(bound_capacity(&store)?, capacity(selected));
        let failure = store
            .prepare_bootstrap_reservation(&explicit_yard(other)?)
            .err()
            .ok_or("cross binding accepted")?;
        assert_eq!(failure.error, CustodyStoreError::Projection);
        assert_eq!(
            bound_capacity(failure.owner.as_ref().ok_or("owner lost")?)?,
            capacity(selected)
        );
        assert!(failure.owner.as_ref().ok_or("owner lost")?.frozen);
        root.no_checkpoint();
        drop(failure);
        assert_writer_fence(&root);
        assert!(SessionStore::open(&root.path, None).is_err());
        let root = Root::new()?;
        let (store, _) = SessionStore::open(&root.path, None)
            .map_err(show)?
            .prepare_bootstrap_reservation(&explicit_yard(selected)?)
            .map_err(show)?;
        let incoming = custody(explicit_yard(other)?)?;
        let before = encoded(&incoming)?;
        let failure = store
            .checkpoint(incoming, deadline())
            .err()
            .ok_or("cross checkpoint accepted")?;
        assert_eq!(failure.error, CustodyStoreError::Record);
        assert_eq!(
            encoded(failure.custody.as_ref().ok_or("custody lost")?)?,
            before
        );
        assert_eq!(
            bound_capacity(failure.owner.as_ref().ok_or("owner lost")?)?,
            capacity(selected)
        );
        root.no_checkpoint();
        drop(failure);
        assert_writer_fence(&root);
        assert!(SessionStore::open(&root.path, None).is_err());
    }
    Ok(())
}

fn ready_legacy_transport() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (exchange, b) = crate::assembly::assemble_resource_yard_with_policy(
        SessionPolicy::Railway60,
        crate::assembly::resource_yard_motion_profile()?,
        YardPolicy::Legacy8,
    )?;
    let t = Rc::new(RefCell::new(Trace {
        cap: 127,
        ..Trace::default()
    }));
    let mut c = BoundedConnection::new_bounded(
        Script(t.clone()),
        exchange,
        b,
        Instant::now() + Duration::from_secs(77),
    )
    .map_err(show)?;
    pump(&mut c)?;
    inject(&mut c, &t, 7, b"\x01\x09minecraft\x04core\x0426.3", true)?;
    inject(&mut c, &t, 3, &[], true)?;
    inject(&mut c, &t, 0x0b, &1f32.to_be_bytes(), true)?;
    inject(&mut c, &t, 0x2c, &[], true)?;
    let pending = c
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial correction")?;
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut c, &t, 0, ack.as_bytes(), true)?;
    assert!(c.bootstrap().ready_for_actions());
    Ok((c, t))
}
#[test]
fn legacy_transport_failure_retains_committed_wear_drop_and_exact_profile() -> Result<(), String> {
    let (mut c, t) = ready_legacy_transport()?;
    mine(&mut c, &t)?;
    let before = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    t.borrow_mut().fail = true;
    // A selection echo uses actual output admission and the scripted write fault.
    let bytes = gameplay::encode_serverbound(
        &ServerboundGameplay::SelectedSlot(0),
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    assert!(
        inject(
            &mut c,
            &t,
            ServerboundGameplay::SelectedSlot(0).id(),
            bytes.as_bytes(),
            false
        )
        .is_err()
    );
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.resource_snapshot(), Some(&before));
    assert_eq!(saved.actor().inventory.max_count(), 8);
    assert_eq!(
        saved.actor().inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    let restored = decoded(&record(&saved)?)?;
    let b =
        crate::assembly::bootstrap_from_template(&restored, &explicit_yard(YardPolicy::Legacy8)?)?;
    assert_eq!(encoded(&custody(b)?)?, encoded(&saved)?);
    Ok(())
}

#[cfg(unix)]
fn save_legacy(root: &Root) -> Result<(PlayableRecord, Vec<u8>), String> {
    let (store, _) = SessionStore::open(&root.path, None)
        .map_err(show)?
        .prepare_bootstrap_reservation(&explicit_yard(YardPolicy::Legacy8)?)
        .map_err(show)?;
    let saved = store
        .checkpoint(changed_legacy_custody()?, deadline())
        .map_err(show)?;
    assert_eq!(saved.generation, 1);
    let expected = record(&saved.custody)?;
    let bytes = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
    drop(saved);
    Ok((expected, bytes))
}
#[cfg(unix)]
#[test]
fn unix_saved_legacy_reservation_post_identity_projection_and_second_epoch_preserve_exact_custody()
-> Result<(), String> {
    let root = Root::new()?;
    let (expected, bytes) = save_legacy(&root)?;
    let template = explicit_yard(YardPolicy::Legacy8)?;
    let (store, reserved) = SessionStore::open(&root.path, Some(1))
        .map_err(show)?
        .prepare_bootstrap_reservation(&template)
        .map_err(show)?;
    let reserved = reserved.ok_or("reservation missing")?;
    let saved = store.resumed().ok_or("saved custody lost")?;
    // This is a simulated matching-identity boundary, not a sealed auth receipt.
    assert!(saved.matches_identity(&ID));
    let actual = crate::assembly::bootstrap_from_template(saved, &template)?;
    assert_eq!(reserved.initial_bytes(), actual.initial_bytes());
    assert_eq!(reserved.staged_bytes(), actual.staged_bytes());
    assert_eq!(record(&custody(reserved)?)?, expected);
    let terminal = custody(actual)?;
    assert_eq!(record(&terminal)?, expected);
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        bytes
    );
    let second = store.checkpoint(terminal, deadline()).map_err(show)?;
    assert_eq!(second.generation, 2);
    drop(second);
    let (store, projected) = SessionStore::open(&root.path, Some(2))
        .map_err(show)?
        .prepare_bootstrap_reservation(&template)
        .map_err(show)?;
    assert_eq!(
        record(&custody(projected.ok_or("second projection")?)?)?,
        expected
    );
    assert_eq!(bound_capacity(&store)?, 8);
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_saved_profile_cross_template_refusal_keeps_bytes_complete_owner_and_fence()
-> Result<(), String> {
    for (selected, other) in [
        (YardPolicy::Legacy8, YardPolicy::Material64),
        (YardPolicy::Material64, YardPolicy::Legacy8),
    ] {
        let root = Root::new()?;
        let (store, _) = SessionStore::open(&root.path, None)
            .map_err(show)?
            .prepare_bootstrap_reservation(&explicit_yard(selected)?)
            .map_err(show)?;
        let terminal = if selected == YardPolicy::Legacy8 {
            changed_legacy_custody()?
        } else {
            custody(explicit_yard(selected)?)?
        };
        let expected = record(&terminal)?;
        drop(store.checkpoint(terminal, deadline()).map_err(show)?);
        let bytes = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
        let failure = SessionStore::open(&root.path, Some(1))
            .map_err(show)?
            .prepare_bootstrap_reservation(&explicit_yard(other)?)
            .err()
            .ok_or("cross projection accepted")?;
        assert_eq!(failure.error, CustodyStoreError::Projection);
        let owner = failure.owner.as_ref().ok_or("owner lost")?;
        assert!(owner.frozen);
        assert_eq!(bound_capacity(owner)?, capacity(selected));
        assert_eq!(
            record(owner.resumed().ok_or("saved custody lost")?)?,
            expected
        );
        assert_eq!(
            fs::read(root.path.join("playable.ilpf")).map_err(show)?,
            bytes
        );
        drop(failure);
        assert_writer_fence(&root);
        assert!(SessionStore::open(&root.path, Some(1)).is_err());
        assert_eq!(
            fs::read(root.path.join("playable.ilpf")).map_err(show)?,
            bytes
        );
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_legacy_failed_temp_checkpoint_retains_exact_terminal_and_prior_file_after_drop()
-> Result<(), String> {
    let root = Root::new()?;
    let (expected, bytes) = save_legacy(&root)?;
    let (store, projection) = SessionStore::open(&root.path, Some(1))
        .map_err(show)?
        .prepare_bootstrap_reservation(&explicit_yard(YardPolicy::Legacy8)?)
        .map_err(show)?;
    let terminal = custody(projection.ok_or("projection missing")?)?;
    assert_eq!(record(&terminal)?, expected);
    fs::write(
        root.path.join("playable.ilpf.tmp"),
        b"owned compatibility failure sentinel",
    )
    .map_err(show)?;
    let failure = store
        .checkpoint(terminal, deadline())
        .err()
        .ok_or("temp overwrite accepted")?;
    assert_eq!(failure.error, CustodyStoreError::Save);
    assert_eq!(
        record(failure.custody.as_ref().ok_or("custody lost")?)?,
        expected
    );
    assert!(failure.owner.as_ref().ok_or("writer lost")?.frozen);
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        bytes
    );
    drop(failure);
    assert_writer_fence(&root);
    assert!(SessionStore::open(&root.path, Some(1)).is_err());
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        bytes
    );
    assert_eq!(
        fs::read(root.path.join("playable.ilpf.tmp")).map_err(show)?,
        b"owned compatibility failure sentinel"
    );
    Ok(())
}
