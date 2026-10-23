//! Joined regression for the configured Railway legacy yard, not C5 activation.
//! Script begins after sealed online admission; it cannot prove account login.
use super::*;
use crate::session_lifecycle::SessionPersistence;
use ironleaf_java::configuration_exchange::ConfigurationExchange;

#[test]
fn legacy_empty_selected_drop_preserves_mining_custody_until_timed_finish() -> Result<(), String> {
    // Actual enabled Legacy8 assembly and framed post-service loading. Ordinary
    // Q controls are not block predictions: retained26.3 facts bind5=one,4=all.
    // No production defect is assumed; this joins previously separate coverage.
    let (mut connection, trace) = legacy_ready_with_initial_input(&[])?;
    assert_eq!(connection.bootstrap().policy(), SessionPolicy::Railway60);
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(2),
    )?;
    let target = BlockPos { x: 10, y: 0, z: 8 };
    send(&mut connection, &trace, dig(0, 1)?)?;
    let attempt = connection
        .bootstrap()
        .gameplay()
        .mining_attempt()
        .ok_or("bare-hand attempt")?;
    assert_eq!(attempt.selected_slot(), 2);
    assert_eq!(attempt.held(), None);
    assert!(!attempt.suitable_tool());
    let (inventory, actor_revision, world_revision, resources) = {
        let host = connection.bootstrap().gameplay().host();
        let actor = host.actor().map_err(show)?;
        assert!(actor.inventory.slots()[2].is_none());
        assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
        (
            actor.inventory.clone(),
            actor.revision,
            host.editor().revision(),
            host.resource_snapshot().map_err(show)?,
        )
    };
    let state = connection.bootstrap().gameplay().inventory_state();
    let ack = connection.bootstrap().gameplay().pending_ack();
    assert_eq!(ack, Some(1));
    let mut driver = SessionTickDriver::new(0, 20_000_000_000, 50_000_000).map_err(show)?;
    let mut now = 0;
    assert!(matches!(
        driver
            .poll(now, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));

    // Coalesce repeated literal zero-sequence controls, then fragment the first
    // frame header. Their out-of-world target cannot select the starter stack.
    let mut bytes = Vec::new();
    for action in [5, 5, 4] {
        let packet = ServerboundGameplay::Action(gameplay::PlayerAction {
            action,
            packed_position: i64::MIN,
            face: 0,
            sequence: 0,
        });
        let payload = gameplay::encode_serverbound(
            &packet,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        bytes.extend_from_slice(&frame(packet.id(), payload.as_bytes())?);
    }
    trace.borrow_mut().input.push_back(bytes[..1].to_vec());
    trace.borrow_mut().input.push_back(bytes[1..].to_vec());
    pump(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().inventory_state(),
        state + 3
    );
    assert_eq!(connection.bootstrap().gameplay().pending_ack(), ack);
    assert_eq!(
        connection.bootstrap().gameplay().mining_attempt(),
        Some(attempt)
    );
    assert_eq!(connection.bootstrap().gameplay().ground_tick(), 0);
    assert_eq!(connection.bootstrap().gameplay().selected(), 2);
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.actor().map_err(show)?.revision, actor_revision);
    assert_eq!(host.actor().map_err(show)?.inventory, &inventory);
    assert_eq!(host.editor().revision(), world_revision);
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
    assert_eq!(host.resource_snapshot().map_err(show)?, resources);
    assert_eq!(host.cursor(), None);
    assert!(host.ground_items().is_empty());
    assert!(matches!(
        driver
            .poll(now, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));

    // Original timing/custody must remain usable. Neither a drop packet nor its
    // output grants an interval, cancels/restarts the attempt or wears the pick.
    let intervals = attempt
        .ready_at()
        .checked_sub(attempt.started_at())
        .ok_or("mining deadline order")?;
    assert!(intervals > 1 && intervals <= 400);
    for earned in 1..=intervals {
        driven_interval(&mut connection, &mut driver, &mut now)?;
        assert_eq!(connection.bootstrap().gameplay().ground_tick(), earned);
        let current = connection
            .bootstrap()
            .gameplay()
            .mining_attempt()
            .ok_or("retained bare-hand attempt")?;
        assert_eq!(current.started_at(), attempt.started_at());
        assert_eq!(current.ready_at(), attempt.ready_at());
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
        assert_eq!(host.actor().map_err(show)?.inventory, &inventory);
        assert!(host.ground_items().is_empty());
    }
    send(&mut connection, &trace, dig(3, 2)?)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(2));
    assert_eq!(host.editor().revision(), world_revision + 1);
    assert_eq!(host.actor().map_err(show)?.inventory, &inventory);
    assert!(host.ground_items().is_empty()); // Unsuitable bare hands earn no cobble.
    let before = resources.ok_or("initial resource custody")?;
    let after = host
        .resource_snapshot()
        .map_err(show)?
        .ok_or("final resource custody")?;
    let mut expected_ledger = before.ledger;
    expected_ledger.revision += 1;
    expected_ledger.destroyed_material += 1;
    assert_eq!(after.ledger, expected_ledger);
    assert_eq!(after.ground.entries, before.ground.entries);
    assert_eq!(after.ground.next_id, before.ground.next_id);
    assert_eq!(connection.bootstrap().gameplay().pending_ack(), Some(2));
    let saved =
        SessionCustody::from_motion_parts(connection.close_into_session_parts().map_err(show)?, ID);
    let encoded = record(&saved)?;
    let restored = decoded(&encoded)?;
    assert_eq!(record(&restored)?, encoded);
    assert_eq!(restored.actor().inventory, inventory);
    assert_eq!(
        restored
            .resource_snapshot()
            .ok_or("restored resources")?
            .ledger,
        expected_ledger
    );
    Ok(())
}

#[test]
fn legacy_crouch_edge_mined_hole_clamps_and_failed_correction_retains_custody() -> Result<(), String>
{
    for fail_correction in [false, true] {
        let (mut connection, trace) = legacy_ready()?;
        let mut driver = SessionTickDriver::new(0, 20_000_000_000, 50_000_000).map_err(show)?;
        let mut now = 0;
        assert!(matches!(
            driver
                .poll(now, connection.scheduling_ready(), 0)
                .map_err(show)?,
            TickDecision::Wait { .. }
        ));
        send(
            &mut connection,
            &trace,
            ServerboundGameplay::SelectedSlot(1),
        )?;
        send(&mut connection, &trace, dig(0, 1)?)?;
        for _ in 0..10 {
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        send(&mut connection, &trace, dig(3, 2)?)?;
        for _ in 0..11 {
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        let hole = BlockPos { x: 10, y: 0, z: 8 };
        assert_eq!(
            connection
                .bootstrap()
                .gameplay()
                .host()
                .editor()
                .block(hole)
                .map_err(show)?,
            BlockState(2)
        );
        // The ledge comes from an actual owned pick/harvest/pickup, not a world
        // edit, grant or replacement snapshot. Its exact item/wear ledger stays.
        for x in [8.7, 8.9, 9.1] {
            send(&mut connection, &trace, movement(x))?;
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        inject(&mut connection, &trace, 0x2b, &[0x20], true)?;
        for x in [
            9.2, 9.3, 9.4, 9.5, 9.6, 9.7, 9.8, 9.9, 10.0, 10.1, 10.2, 10.25,
        ] {
            send(&mut connection, &trace, movement(x))?;
            driven_interval(&mut connection, &mut driver, &mut now)?;
            assert!(
                connection
                    .bootstrap()
                    .gameplay()
                    .pending_teleport()
                    .is_none()
            );
        }
        let (position, tick, world_revision, inventory, resources) = {
            let host = connection.bootstrap().gameplay().host();
            assert!(host.motion_snapshot().ok_or("motion")?.grounded);
            assert!(host.motion_snapshot().ok_or("motion")?.controls.crouching);
            (
                host.position(),
                host.motion_tick(),
                host.editor().revision(),
                host.actor().map_err(show)?.inventory.clone(),
                host.resource_snapshot().map_err(show)?,
            )
        };
        assert!((position[0] - 10.25).abs() < 1.0e-12);
        if fail_correction {
            let packet = movement(10.37);
            let payload = gameplay::encode_serverbound(
                &packet,
                GameplayLimits {
                    maximum_payload_bytes: 64,
                },
            )
            .map_err(show)?;
            let drained = trace.borrow().output.len();
            trace.borrow_mut().cap = 1;
            trace
                .borrow_mut()
                .input
                .push_back(frame(packet.id(), payload.as_bytes())?);
            for _ in 0..64 {
                if trace.borrow().output.len() > drained {
                    break;
                }
                connection.poll().map_err(show)?;
            }
            assert_eq!(trace.borrow().output.len() - drained, 1);
            assert!(
                connection
                    .bootstrap()
                    .gameplay()
                    .pending_teleport()
                    .is_some()
            );
            trace.borrow_mut().fail = true;
            assert!(connection.poll().is_err());
            assert!(connection.is_closed());
        } else {
            // An unclamped peer position cannot override safe motion. Prediction
            // refuses it and preencodes the current-position correction, no time.
            send(&mut connection, &trace, movement(10.37))?;
            let pending = connection
                .bootstrap()
                .gameplay()
                .pending_teleport()
                .ok_or("edge correction")?;
            assert_eq!(pending.position(), position);
        }
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(host.position(), position);
        assert_eq!(host.motion_tick(), tick);
        assert_eq!(host.editor().revision(), world_revision);
        assert_eq!(host.actor().map_err(show)?.inventory, &inventory);
        assert_eq!(host.resource_snapshot().map_err(show)?, resources);
        if !fail_correction {
            acknowledge_correction(&mut connection, &trace)?;
            assert_eq!(connection.bootstrap().gameplay().host().motion_tick(), tick);
            // A client-clamped small step remains legitimate and commits only
            // on its earned interval. Releasing crouch can then leave the ledge.
            send(&mut connection, &trace, movement(10.27))?;
            assert_eq!(
                connection.bootstrap().gameplay().host().position(),
                position
            );
            driven_interval(&mut connection, &mut driver, &mut now)?;
            assert!(
                connection
                    .bootstrap()
                    .gameplay()
                    .host()
                    .motion_snapshot()
                    .ok_or("clamped motion")?
                    .grounded
            );
            inject(&mut connection, &trace, 0x2b, &[0], true)?;
            send(&mut connection, &trace, movement(10.5))?;
            driven_interval(&mut connection, &mut driver, &mut now)?;
            let host = connection.bootstrap().gameplay().host();
            assert!(!host.motion_snapshot().ok_or("standing motion")?.grounded);
            assert!((host.position()[0] - 10.5).abs() < 1.0e-12);
            assert_eq!(host.actor().map_err(show)?.inventory, &inventory);
            assert_eq!(host.editor().revision(), world_revision);
        }
        let saved = SessionCustody::from_motion_parts(
            connection.close_into_session_parts().map_err(show)?,
            ID,
        );
        let encoded = record(&saved)?;
        let saved_world = saved
            .editor()
            .capture_projection_source(4096)
            .map_err(show)?;
        let restored = decoded(&encoded)?;
        assert_eq!(record(&restored)?, encoded);
        assert_eq!(restored.actor().inventory, inventory);
        assert_eq!(
            restored
                .editor()
                .capture_projection_source(4096)
                .map_err(show)?,
            saved_world
        );
    }
    Ok(())
}

fn legacy_template() -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    crate::assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        crate::yard_policy::YardPolicy::Legacy8
            .gameplay(crate::assembly::resource_yard_motion_profile()?),
    )
}

#[cfg(unix)]
fn reconnect_saved(
    saved: &SessionCustody,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (configuration, template) = legacy_template()?;
    let before = record(saved)?;
    let bootstrap = crate::assembly::bootstrap_from_template(saved, &template)?;
    assert_eq!(record(saved)?, before);
    assert!(!bootstrap.ready_for_actions());
    let trace = Rc::new(RefCell::new(Trace {
        cap: 127,
        ..Trace::default()
    }));
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        configuration,
        bootstrap,
        Instant::now() + Duration::from_secs(77),
    )
    .map_err(show)?;
    pump(&mut connection)?;
    inject(
        &mut connection,
        &trace,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        true,
    )?;
    inject(&mut connection, &trace, 3, &[], true)?;
    inject(&mut connection, &trace, 0x0b, &1f32.to_be_bytes(), true)?;
    inject(&mut connection, &trace, 0x2c, &[], true)?;
    acknowledge_correction(&mut connection, &trace)?;
    assert!(connection.bootstrap().ready_for_actions());
    assert_eq!(record(saved)?, before);
    Ok((connection, trace))
}

fn acknowledge_correction(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<(), String> {
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("owned correction")?;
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
    inject(connection, trace, 0, ack.as_bytes(), true)
}

#[test]
fn legacy_worker_first_jump_mine_place_and_paired_epoch_reconnect_preserve_custody()
-> Result<(), String> {
    // Each ending owns a different disposable root. No environment, existing
    // save, authentication fixture or default persistence setting is replaced.
    for ending in 0..3 {
        let root = Root::new()?;
        assert!(
            SessionPersistence::from_pair(Some(root.path.clone().into_os_string()), None).is_err()
        );
        let persistence = SessionPersistence::from_pair(
            Some(root.path.clone().into_os_string()),
            Some("fresh".into()),
        )
        .map_err(show)?;
        let store = crate::session_custody::optional_from_configuration(&persistence)
            .map_err(show)?
            .ok_or("explicit paired writer")?;
        let (_, template) = legacy_template()?;
        let (store, reservation) = store
            .prepare_bootstrap_reservation(&template)
            .map_err(show)?;
        assert!(reservation.is_none());
        assert!(store.resumed().is_none());
        root.no_checkpoint();

        // The existing worker-policy fixture sends held input before the initial
        // position ACK and asserts that neither input nor ACK grants model time.
        let (mut connection, trace) = legacy_ready_with_initial_input(&[0x10])?;
        assert_eq!(connection.bootstrap().policy(), SessionPolicy::Railway60);
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_tick(),
            Some(0)
        );
        let mut driver = SessionTickDriver::new(0, 10_000_000_000, 50_000_000).map_err(show)?;
        let mut now = 0;
        assert!(matches!(
            driver
                .poll(now, connection.scheduling_ready(), 0)
                .map_err(show)?,
            TickDecision::Wait { .. }
        ));
        driven_interval(&mut connection, &mut driver, &mut now)?;
        assert!(connection.bootstrap().gameplay().host().position()[1] > 1.0);
        inject(&mut connection, &trace, 0x2b, &[0], true)?;
        for _ in 0..64 {
            if connection
                .bootstrap()
                .gameplay()
                .host()
                .motion_snapshot()
                .ok_or("motion")?
                .grounded
            {
                break;
            }
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        assert!(
            connection
                .bootstrap()
                .gameplay()
                .host()
                .motion_snapshot()
                .ok_or("landed motion")?
                .grounded
        );
        assert_eq!(
            connection.bootstrap().gameplay().host().position(),
            [8.5, 1.0, 8.5]
        );

        // A real correction in this same connection supplies no mining interval.
        let before_tick = connection.bootstrap().gameplay().ground_tick();
        let inventory = connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .clone();
        let resources = connection
            .bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?;
        send(&mut connection, &trace, movement(15.0))?;
        assert!(!connection.scheduling_ready());
        assert_eq!(connection.bootstrap().gameplay().ground_tick(), before_tick);
        acknowledge_correction(&mut connection, &trace)?;
        assert!(connection.scheduling_ready());
        assert_eq!(
            connection
                .bootstrap()
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory,
            &inventory
        );
        assert_eq!(
            connection
                .bootstrap()
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?,
            resources
        );
        for x in [8.7, 8.9, 9.1] {
            send(&mut connection, &trace, movement(x))?;
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        send(
            &mut connection,
            &trace,
            ServerboundGameplay::SelectedSlot(1),
        )?;
        let target = BlockPos { x: 10, y: 0, z: 8 };
        send(&mut connection, &trace, dig(0, 1)?)?;
        for _ in 0..2 {
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        send(&mut connection, &trace, dig(2, 2)?)?;
        for _ in 0..15 {
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
        assert!(host.ground_items().is_empty());
        assert_eq!(
            host.resource_snapshot()
                .map_err(show)?
                .ok_or("resources")?
                .ledger
                .spent_wear,
            0
        );

        send(&mut connection, &trace, dig(0, 3)?)?;
        let action = connection
            .diagnostics()
            .last_mining_action
            .ok_or("mining trace")?;
        assert_eq!(
            (action.selected, action.grounded, action.outcome),
            (1, Some(true), "accepted")
        );
        let attempt = action.attempt.ok_or("selected tool attempt")?;
        assert_eq!(attempt.ready_at() - attempt.started_at(), 10);
        for _ in 0..9 {
            driven_interval(&mut connection, &mut driver, &mut now)?;
            let host = connection.bootstrap().gameplay().host();
            assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
            assert!(host.ground_items().is_empty());
            assert_eq!(
                host.actor().map_err(show)?.inventory.slots()[1]
                    .and_then(|s| s.wear())
                    .map(|w| w.damage()),
                Some(0)
            );
        }
        driven_interval(&mut connection, &mut driver, &mut now)?;
        send(&mut connection, &trace, dig(3, 4)?)?;
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(host.editor().block(target).map_err(show)?, BlockState(2));
        assert_eq!(host.ground_items().len(), 1);
        assert_eq!(
            host.actor().map_err(show)?.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(1)
        );
        assert_eq!(
            host.resource_snapshot()
                .map_err(show)?
                .ok_or("resources")?
                .ledger
                .spent_wear,
            1
        );
        for _ in 0..11 {
            driven_interval(&mut connection, &mut driver, &mut now)?;
        }
        let host = connection.bootstrap().gameplay().host();
        assert!(host.ground_items().is_empty());
        assert_eq!(
            host.actor()
                .map_err(show)?
                .inventory
                .slots()
                .iter()
                .flatten()
                .filter(|s| s.wear().is_none())
                .map(|s| u64::from(s.count()))
                .sum::<u64>(),
            9
        );

        // Spend the picked-up ninth unit, not another starter grant. The full
        // legacy8 stack remains in slot0; pickup must use the next empty slot.
        assert_eq!(
            host.actor().map_err(show)?.inventory.slots()[2].map(|s| s.count()),
            Some(1)
        );
        send(
            &mut connection,
            &trace,
            ServerboundGameplay::SelectedSlot(2),
        )?;
        let support = BlockPos { x: 10, y: -1, z: 8 };
        let support_before = connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(support)
            .map_err(show)?;
        let revision = connection.bootstrap().gameplay().host().editor().revision();
        send(
            &mut connection,
            &trace,
            ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
                hand: 0,
                packed_position: ironleaf_java::packed_position::pack(10, -1, 8).map_err(show)?,
                face: 1,
                relative_hit: [0.5; 3],
                inside: false,
                world_border_hit: false,
                sequence: 5,
            }),
        )?;
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
        assert_eq!(host.editor().block(support).map_err(show)?, support_before);
        assert_eq!(host.editor().revision(), revision + 1);
        assert!(host.actor().map_err(show)?.inventory.slots()[2].is_none());
        let inventory = host.actor().map_err(show)?.inventory.clone();
        let resources = host.resource_snapshot().map_err(show)?;
        #[cfg(unix)]
        let position = host.position();

        match ending {
            0 => {}
            1 => {
                assert!(send(&mut connection, &trace, dig(3, 4)?).is_err());
                assert!(connection.is_closed());
            }
            2 => {
                // Stage a genuine correction frame without draining it. Failing
                // its write must keep the same committed world and inventory.
                let packet = movement(15.0);
                let body = gameplay::encode_serverbound(
                    &packet,
                    GameplayLimits {
                        maximum_payload_bytes: 64,
                    },
                )
                .map_err(show)?;
                trace.borrow_mut().cap = 0;
                trace
                    .borrow_mut()
                    .input
                    .push_back(frame(packet.id(), body.as_bytes())?);
                for _ in 0..64 {
                    if connection.observation().pending_output_bytes > 0 {
                        break;
                    }
                    connection.poll().map_err(show)?;
                }
                assert!(connection.observation().pending_output_bytes > 0);
                trace.borrow_mut().fail = true;
                assert!(connection.poll().is_err());
                assert!(connection.is_closed());
            }
            _ => return Err("unknown finite terminal variant".into()),
        }
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(host.actor().map_err(show)?.inventory, &inventory);
        assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
        assert_eq!(host.editor().block(support).map_err(show)?, support_before);
        // Capture the actual terminal state, including the trusted clock.
        let terminal_resources = host.resource_snapshot().map_err(show)?;
        assert_eq!(
            terminal_resources.as_ref().map(|r| r.ledger),
            resources.as_ref().map(|r| r.ledger)
        );
        let custody = SessionCustody::from_motion_parts(
            connection.close_into_session_parts().map_err(show)?,
            ID,
        );
        assert_eq!(custody.item_count(), 9);
        let expected = record(&custody)?;
        let result = store.checkpoint(custody, deadline());
        #[cfg(windows)]
        {
            let failure = result
                .err()
                .ok_or("Windows invented directory durability")?;
            assert_eq!(failure.error, CustodyStoreError::Unconfirmed);
            assert_eq!(
                record(failure.custody.as_ref().ok_or("retained custody")?)?,
                expected
            );
            assert!(failure.owner.as_ref().ok_or("retained writer")?.frozen);
            drop(failure);
            assert!(root.path.join(".ironleaf-writer.lock").is_file());
            assert!(SessionStore::open(&root.path, Some(1)).is_err());
        }
        #[cfg(unix)]
        {
            let saved = result.map_err(show)?;
            assert_eq!(saved.generation, 1);
            assert!(persistence.after_confirmed_save(2).is_err());
            let resumed_pair = persistence
                .after_confirmed_save(saved.generation)
                .map_err(show)?;
            assert_eq!(resumed_pair.root(), Some(root.path.as_path()));
            assert_eq!(
                resumed_pair
                    .epoch()
                    .ok_or("resume epoch")?
                    .expected_generation(),
                Some(1)
            );
            drop(saved);
            let store = crate::session_custody::optional_from_configuration(&resumed_pair)
                .map_err(show)?
                .ok_or("paired reopened store")?;
            let (_, template) = legacy_template()?;
            let (store, reservation) = store
                .prepare_bootstrap_reservation(&template)
                .map_err(show)?;
            assert!(reservation.is_some());
            assert_eq!(store.epoch(), Some(1));
            let restored = store.resumed().ok_or("disk restored custody")?;
            assert!(restored.matches_identity(&ID));
            assert_eq!(record(restored)?, expected);
            let (reconnected, _) = reconnect_saved(restored)?;
            let host = reconnected.bootstrap().gameplay().host();
            assert_eq!(host.actor().map_err(show)?.inventory, &inventory);
            assert_eq!(host.position(), position);
            assert_eq!(host.resource_snapshot().map_err(show)?, terminal_resources);
            assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
            assert_eq!(host.editor().block(support).map_err(show)?, support_before);
            let custody = SessionCustody::from_motion_parts(
                reconnected.close_into_session_parts().map_err(show)?,
                ID,
            );
            assert_eq!(record(&custody)?, expected);
            let saved = store.checkpoint(custody, deadline()).map_err(show)?;
            assert_eq!(saved.generation, 2);
            let next_pair = resumed_pair
                .after_confirmed_save(saved.generation)
                .map_err(show)?;
            drop(saved);
            let reopened = crate::session_custody::optional_from_configuration(&next_pair)
                .map_err(show)?
                .ok_or("second paired reopen")?;
            assert_eq!(reopened.epoch(), Some(2));
            assert_eq!(
                record(reopened.resumed().ok_or("second restored custody")?)?,
                expected
            );
            drop(reopened);
            let committed_bytes = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
            let stale_pair = SessionPersistence::from_pair(
                Some(root.path.clone().into_os_string()),
                Some("1".into()),
            )
            .map_err(show)?;
            let stale = crate::session_custody::optional_from_configuration(&stale_pair)
                .err()
                .ok_or("stale epoch reopened newer save")?;
            assert_eq!(stale.error, CustodyStoreError::Load);
            assert_eq!(
                fs::read(root.path.join("playable.ilpf")).map_err(show)?,
                committed_bytes
            );
            drop(stale);
            assert!(SessionStore::open(&root.path, None).is_err());
        }
    }
    Ok(())
}
