//! Original finite RED reproductions through deployed-policy framed paths.
//! Synthetic delivery schedules are not captured client/network timing.
use super::*;
use ironleaf_host::tick_scheduler::{SessionTickDriver, TickDecision};

fn legacy_ready() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (exchange, bootstrap) = crate::assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        crate::gameplay_mode::GameplayMode::ResourceYardLegacy8 {
            profile: crate::assembly::resource_yard_motion_profile()?,
        },
    )?;
    assert_eq!(bootstrap.gameplay().mapping().fill_id, 14);
    assert_eq!(bootstrap.gameplay().mapping().item_id, 62);
    assert_eq!(
        bootstrap
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .max_count(),
        8
    );
    let trace = Rc::new(RefCell::new(Trace {
        cap: 127,
        ..Trace::default()
    }));
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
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
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial")?;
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
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    assert!(connection.bootstrap().ready_for_actions());
    assert!(connection.scheduling_ready());
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none()
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.5, 1.0, 8.5]
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    trace.borrow_mut().cap = 4096;
    Ok((connection, trace))
}
fn movement(x: f64) -> ServerboundGameplay {
    ServerboundGameplay::Move(gameplay::Movement {
        position: Some([x, 1.0, 8.5]),
        rotation: None,
        flags: 0,
    })
}
fn dig(action: u8, sequence: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::Action(gameplay::PlayerAction {
        action,
        sequence,
        packed_position: ironleaf_java::packed_position::pack(10, 0, 8).map_err(show)?,
        face: 1,
    }))
}

#[test]
fn due_interval_survives_actual_transport_backpressure() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    // One explicit setup interval stages the original health output. No client
    // packet is treated as time; the following clock starts from this model.
    connection.tick().map_err(show)?;
    trace.borrow_mut().cap = 0;
    assert!(matches!(
        connection.poll().map_err(show)?,
        DiagnosticProgress::Pending
    ));
    assert!(connection.observation().pending_output_bytes > 0);
    assert!(connection.scheduling_ready()); // The real native-loop predicate.
    let before = connection.bootstrap().gameplay().host().motion_tick();
    let mut driver = SessionTickDriver::new(0, 1_000_000_000, 50_000_000).map_err(show)?;
    assert!(matches!(
        driver
            .poll(
                0,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    assert!(matches!(
        driver
            .poll(
                50_000_000,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Ready(_)
    ));
    // Actual BoundedConnection, not a fake tick callback, refuses the write.
    assert!(matches!(
        connection.tick(),
        Err(
            ironleaf_host::diagnostic_connection::DiagnosticError::Bootstrap(
                ironleaf_host::candidate_bootstrap::BootstrapError::OutputPending
            )
        )
    ));
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        before
    );
    trace.borrow_mut().cap = 1;
    pump(&mut connection)?;
    assert!(
        matches!(
            driver
                .poll(
                    51_000_000,
                    connection.scheduling_ready(),
                    connection.bootstrap().gameplay().ground_tick()
                )
                .map_err(show)?,
            TickDecision::Ready(_)
        ),
        "a real deferred step must retain its already-due server interval"
    );
    Ok(())
}

#[test]
fn due_interval_survives_actual_correction_ack_readiness_gate() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut gated = SessionTickDriver::new(0, 1_000_000_000, 50_000_000).map_err(show)?;
    assert!(matches!(
        gated
            .poll(
                0,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    // Intentionally excessive motion requires the existing correction protocol.
    send(&mut connection, &trace, movement(9.5))?;
    assert!(!connection.scheduling_ready());
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("correction")?;
    assert!(matches!(
        gated
            .poll(
                50_000_000,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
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
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    assert!(connection.scheduling_ready());
    assert!(
        matches!(
            gated
                .poll(
                    51_000_000,
                    connection.scheduling_ready(),
                    connection.bootstrap().gameplay().ground_tick()
                )
                .map_err(show)?,
            TickDecision::Ready(_)
        ),
        "readiness must not consume an uncommitted interval"
    );
    Ok(())
}

#[test]
fn two_framed_normal_walk_segments_in_one_burst_use_two_trusted_intervals() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut burst = Vec::new();
    for x in [8.7, 8.9] {
        let packet = movement(x);
        let body = gameplay::encode_serverbound(
            &packet,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        burst.extend(frame(packet.id(), body.as_bytes())?);
    }
    trace.borrow_mut().input.push_back(burst);
    pump(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0),
        "packets alone grant no server time"
    );
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none(),
        "two individually valid walking segments must queue without a false correction"
    );
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .position,
        [8.7, 1.0, 8.5]
    );
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .position,
        [8.9, 1.0, 8.5]
    );
    Ok(())
}

#[test]
fn within_reach_validated_cell_crossing_keeps_original_mining_deadline_and_single_effect()
-> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    for x in [8.7, 8.9] {
        send(&mut connection, &trace, movement(x))?;
        step(&mut connection)?;
    }
    let original = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .revision;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(2)
    );
    send(&mut connection, &trace, dig(0, 1)?)?;
    send(&mut connection, &trace, movement(9.1))?;
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .revision,
        original + 1
    );
    for _ in 0..9 {
        step(&mut connection)?;
    }
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(12)
    );
    send(&mut connection, &trace, dig(3, 2)?)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|stack| stack.wear())
            .map(|wear| wear.damage()),
        Some(1),
        "the same validated within-reach walk must not restart a legitimate mining attempt"
    );
    assert_eq!(host.ground_items().len(), 1);
    assert_eq!(
        host.editor()
            .block(ironleaf_model::BlockPos { x: 10, y: 0, z: 8 })
            .map_err(show)?,
        ironleaf_model::BlockState(2)
    );
    Ok(())
}

fn queued_controls_transition(before: u8, after: u8, x: f64) -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    inject(&mut connection, &trace, 0x2b, &[before], true)?;
    send(&mut connection, &trace, movement(x))?;
    inject(&mut connection, &trace, 0x2b, &[after], true)?;
    let current = connection.bootstrap().gameplay().ground_controls();
    assert_eq!(current.sprinting, after & 64 != 0);
    assert_eq!(current.crouching, after & 32 != 0);
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    step(&mut connection)?;
    let gameplay = connection.bootstrap().gameplay();
    assert!(
        gameplay.pending_teleport().is_none(),
        "a validated earlier movement segment must retain its original controls"
    );
    assert_eq!(gameplay.host().motion_tick(), Some(1));
    assert_eq!(gameplay.host().position(), [x, 1.0, 8.5]);
    assert_eq!(
        gameplay.ground_controls(),
        current,
        "completing the earlier segment must also retain the later accepted control intent"
    );
    Ok(())
}

#[test]
fn queued_sprint_then_walk_keeps_earlier_sprint_allowance_and_later_walk_intent()
-> Result<(), String> {
    queued_controls_transition(64, 0, 8.9)
}

#[test]
fn queued_crouch_then_stand_keeps_both_accepted_intents_in_order() -> Result<(), String> {
    queued_controls_transition(32, 0, 8.6)
}

#[test]
fn queued_walk_then_crouch_keeps_earlier_walk_allowance_and_later_stance() -> Result<(), String> {
    queued_controls_transition(0, 32, 8.7)
}
