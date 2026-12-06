//! Original full resource-yard simulations. The scripted transport starts at
//! the trusted post-login boundary; it does not authenticate a real account.
use super::*;
#[path = "hand_swap_resource_yard_tests.rs"]
mod hand_swap_resource_yard_tests;
#[path = "placement_wire_yard_tests.rs"]
mod placement_wire_yard_tests;
#[path = "resource_cadence_yard_tests.rs"]
mod resource_cadence_yard_tests;
#[path = "resource_delayed_yard_tests.rs"]
mod resource_delayed_yard_tests;
#[path = "resource_stack_capacity_yard_tests.rs"]
mod resource_stack_capacity_yard_tests;
#[path = "resource_yard_compatibility_tests.rs"]
mod resource_yard_compatibility_tests;
#[path = "tool_projection_identity_tests.rs"]
mod tool_projection_identity_tests;
use ironleaf_host::diagnostic_connection::{BoundedConnection, DiagnosticProgress};
use ironleaf_java::{
    configuration_exchange::ExchangePhase,
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::{self, GameplayLimits, ServerboundGameplay},
    gameplay_inventory::{self, InventoryPayload},
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_wire::frame::{FrameLimits, decode_uncompressed, encode_uncompressed};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

fn yard() -> Result<CandidateBootstrap, String> {
    crate::assembly::assemble_gameplay(
        POLICY,
        crate::gameplay_mode::GameplayMode::ResourceYard {
            profile: crate::assembly::resource_yard_motion_profile()?,
        },
    )
    .map(|(_, b)| b)
}
fn custody(bootstrap: CandidateBootstrap) -> Result<SessionCustody, String> {
    Ok(SessionCustody::from_motion_parts(
        bootstrap.into_session_parts().map_err(show)?,
        ID,
    ))
}
#[test]
fn resource_yard_is_explicit_qualified_and_owns_one_tool_without_granting_play()
-> Result<(), String> {
    for policy in [POLICY, SessionPolicy::Railway60] {
        let (_, mut b) = crate::assembly::assemble_gameplay(
            policy,
            crate::gameplay_mode::GameplayMode::ResourceYard {
                profile: physics()?,
            },
        )?;
        assert_eq!(b.policy(), policy);
        assert!(!b.ready_for_actions());
        assert_eq!(b.queued_bootstrap(), 24);
        assert_eq!(b.gameplay().mapping().fill_id, 14);
        assert_eq!(b.gameplay().mapping().item_id, 62);
        assert_eq!(
            b.gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory
                .max_count(),
            64
        );
        let resources = b
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?;
        assert_eq!(
            (
                resources.ledger.material_budget,
                resources.ledger.tool_budget,
                resources.ledger.spent_wear
            ),
            (791, 1, 0)
        );
        assert_eq!(resources.ledger.profile.resource_stack_limit(), 64);
        let mut inventory = None;
        while let Some(p) = b.pop_output() {
            if p.id() == 0x12 {
                inventory = Some(
                    gameplay_inventory::decode_inventory_payload(
                        p.id(),
                        p.as_bytes(),
                        ironleaf_java::gameplay_inventory::InventoryLimits {
                            maximum_payload_bytes: 512,
                        },
                    )
                    .map_err(show)?,
                );
            }
        }
        let Some(InventoryPayload::Content(content)) = inventory else {
            return Err("inventory".into());
        };
        assert_eq!(
            content.slots[36].map(|s| (s.item_id, s.count, s.damage)),
            Some((62, 8, None))
        );
        assert_eq!(
            content.slots[37].map(|s| (s.item_id, s.count, s.damage)),
            Some((1037, 1, None))
        );
        assert_eq!(b.gameplay().host().motion_tick(), Some(0));
    }
    Ok(())
}
#[test]
fn resource_source_boundary_accepts_transfer_but_refuses_replacement_and_regression()
-> Result<(), String> {
    let saved = custody(yard()?)?;
    let first = saved.resource_snapshot().ok_or("resources")?.clone();
    let boundary = ToolResourceBoundary::capture(&first).map_err(show)?;
    assert!(boundary.accepts(&first));
    let mut next = first.clone();
    next.ledger.revision += 1;
    next.ledger.spent_wear += 1;
    next.ground.revision += 1;
    next.ground.next_id += 1;
    next.ground.tick += 10;
    assert!(boundary.accepts(&next)); // boundary only; actual owners separately validate ledger equations
    for field in 0..8 {
        let mut bad = next.clone();
        match field {
            0 => bad.ledger.material_budget += 1,
            1 => bad.ledger.tool_budget += 1,
            2 => bad.ledger.profile = super::config()?.profile(),
            3 => bad.ledger.spent_wear = 132,
            4 => bad.ledger.broken_tools = 2,
            5 => bad.ground.next_id = 0,
            6 => bad.ground.tick = 0,
            _ => bad.ledger.destroyed_material = 0,
        }
        let anchor = if field >= 5 {
            ToolResourceBoundary::capture(&next).map_err(show)?
        } else {
            boundary
        };
        if field == 7 {
            bad.ledger.destroyed_material = 0;
            let mut anchored = next.clone();
            anchored.ledger.destroyed_material = 1;
            assert!(
                !ToolResourceBoundary::capture(&anchored)
                    .map_err(show)?
                    .accepts(&bad)
            );
        } else {
            assert!(!anchor.accepts(&bad), "field{field}");
        }
    }
    assert_eq!(ResourceAuthority::Tool(boundary).item_ceiling(9), Some(792));
    assert!(!ResourceAuthority::Tool(boundary).allows(None));
    assert!(!ResourceAuthority::Unsupported.allows(Some(&first)));
    Ok(())
}

#[derive(Default)]
struct Trace {
    input: VecDeque<Vec<u8>>,
    output: Vec<u8>,
    fail: bool,
    cap: usize,
}
struct Script(Rc<RefCell<Trace>>);
impl CandidateTransport for Script {
    fn read(&mut self, dst: &mut [u8]) -> Result<ReadResult, TransportFault> {
        let mut t = self.0.borrow_mut();
        let Some(mut bytes) = t.input.pop_front() else {
            return Ok(ReadResult::Pending);
        };
        let n = dst.len().min(bytes.len());
        dst[..n].copy_from_slice(&bytes[..n]);
        bytes.drain(..n);
        if !bytes.is_empty() {
            t.input.push_front(bytes);
        }
        Ok(ReadResult::Bytes(n))
    }
    fn write(&mut self, src: &[u8]) -> Result<WriteResult, TransportFault> {
        let mut t = self.0.borrow_mut();
        if t.fail {
            return Err(TransportFault);
        }
        let n = src.len().min(t.cap);
        if n == 0 {
            return Ok(WriteResult::Pending);
        }
        t.output.extend_from_slice(&src[..n]);
        Ok(WriteResult::Bytes(n))
    }
}
impl BoundedTransport for Script {
    fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
        Ok(())
    }
    fn write_shutdown(&mut self, b: &[u8]) -> Result<WriteResult, TransportFault> {
        self.write(b)
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        Ok(())
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        Ok(())
    }
}
fn frame(id: i32, bytes: &[u8]) -> Result<Vec<u8>, String> {
    encode_uncompressed(
        id,
        bytes,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 3,
        },
    )
    .map_err(show)
}
fn pump(connection: &mut BoundedConnection<Script>) -> Result<(), String> {
    for _ in 0..4096 {
        if matches!(
            connection.poll().map_err(show)?,
            DiagnosticProgress::Pending
        ) && connection.diagnostics().buffered_input_bytes == 0
            && connection.observation().pending_output_bytes == 0
            && connection.bootstrap().gameplay().queued_outputs() == 0
        {
            return Ok(());
        }
    }
    Err("bounded scripted pump exhausted".into())
}
fn reply_pending_keepalive(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<(), String> {
    for _ in 0..4 {
        let obs = connection.observation();
        if obs.keepalives_issued <= obs.keepalives_accepted || trace.borrow().fail {
            break;
        }
        let id = i64::from(obs.keepalives_issued);
        let bytes = frame(0x1c, &id.to_be_bytes())?;
        trace.borrow_mut().input.push_back(bytes);
        pump(connection)?;
    }
    Ok(())
}
fn inject(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    id: i32,
    bytes: &[u8],
    fragment: bool,
) -> Result<(), String> {
    let bytes = frame(id, bytes)?;
    if fragment {
        trace
            .borrow_mut()
            .input
            .extend(bytes.into_iter().map(|b| vec![b]));
    } else {
        trace.borrow_mut().input.push_back(bytes);
    }
    pump(connection)?;
    reply_pending_keepalive(connection, trace)
}
fn send(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    packet: ServerboundGameplay,
) -> Result<(), String> {
    let bytes = gameplay::encode_serverbound(
        &packet,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(connection, trace, packet.id(), bytes.as_bytes(), true)
}
fn ready() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (exchange, b) = crate::assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        crate::gameplay_mode::GameplayMode::ResourceYard {
            profile: crate::assembly::resource_yard_motion_profile()?,
        },
    )?;
    let trace = Rc::new(RefCell::new(Trace {
        cap: 127,
        ..Trace::default()
    }));
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
        b,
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
    assert_eq!(
        connection.configuration_phase(),
        ExchangePhase::AwaitFinishAck
    );
    inject(&mut connection, &trace, 3, &[], true)?;
    inject(&mut connection, &trace, 0x0b, &1f32.to_be_bytes(), true)?;
    inject(&mut connection, &trace, 0x2c, &[], true)?;
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial teleport")?;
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
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    trace.borrow_mut().cap = 4096;
    Ok((connection, trace))
}
fn action(status: u8, sequence: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::Action(gameplay::PlayerAction {
        action: status,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        sequence,
    }))
}
fn step(connection: &mut BoundedConnection<Script>) -> Result<(), String> {
    connection.tick().map_err(show)?;
    pump(connection)
}
fn mine(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<(), String> {
    send(connection, trace, ServerboundGameplay::SelectedSlot(1))?;
    send(connection, trace, action(0, 3)?)?;
    for _ in 0..10 {
        step(connection)?;
    }
    send(connection, trace, action(3, 4)?)
}
fn tool_click(state: i32, slot: i16, changes: &[(i16, bool)], carried: bool) -> Vec<u8> {
    fn vi(out: &mut Vec<u8>, n: i32) {
        let (b, k) = ironleaf_wire::primitive::encode_varint(n);
        out.extend_from_slice(&b[..k]);
    }
    fn stack(out: &mut Vec<u8>, present: bool) {
        if !present {
            out.push(0);
            return;
        }
        out.push(1);
        vi(out, 1037);
        vi(out, 1);
        vi(out, 1);
        vi(out, 3);
        out.extend_from_slice(&0x5d50d71cu32.to_be_bytes());
        vi(out, 0);
    }
    let mut out = vec![0];
    vi(&mut out, state);
    out.extend_from_slice(&slot.to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    vi(&mut out, changes.len() as i32);
    for (slot, present) in changes {
        out.extend_from_slice(&slot.to_be_bytes());
        stack(&mut out, *present);
    }
    stack(&mut out, carried);
    out
}
#[test]
fn fragmented_configuration_ack_mining_pickup_terminal_record_and_borrowed_resume()
-> Result<(), String> {
    let (mut connection, trace) = ready()?;
    // The same bounded connection exercises motion metadata and real trusted
    // intervals; client notifications themselves do not advance its clock.
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    inject(&mut connection, &trace, 0x2b, &[64], true)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .ground_controls()
            .sprinting
    );
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([8.6, 1.0, 8.5]),
            rotation: Some([90.0, 12.0]),
            flags: 1,
        }),
    )?;
    step(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.6, 1.0, 8.5]
    );
    inject(&mut connection, &trace, 0x2b, &[32], true)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .ground_controls()
            .crouching
    );
    inject(&mut connection, &trace, 0x2b, &[16], true)?;
    let before_tick = connection.bootstrap().gameplay().host().motion_tick();
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([8.6, 1.4199999868869781, 8.5]),
            rotation: None,
            flags: 0,
        }),
    )?;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        before_tick
    );
    step(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().position()[1],
        1.4199999868869781
    );
    inject(&mut connection, &trace, 0x2b, &[0], true)?;
    for _ in 0..20 {
        step(&mut connection)?;
    }
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .grounded
    );
    send(&mut connection, &trace, action(0, 1)?)?;
    send(&mut connection, &trace, action(2, 2)?)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(BlockPos { x: 9, y: 0, z: 8 })
            .map_err(show)?,
        BlockState(9)
    );
    mine(&mut connection, &trace)?;
    let h = connection.bootstrap().gameplay().host();
    assert_eq!(
        h.editor()
            .block(BlockPos { x: 9, y: 0, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(
        h.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    assert_eq!(h.ground_items().len(), 1);
    for _ in 0..11 {
        step(&mut connection)?;
    }
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .ground_items()
            .is_empty()
    );
    let mut ids = Vec::new();
    let bytes = trace.borrow().output.clone();
    let mut input = bytes.as_slice();
    while !input.is_empty() {
        let p = decode_uncompressed(
            input,
            FrameLimits {
                maximum_body_bytes: 262144,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("frame")?;
        ids.push(p.id);
        input = &input[p.consumed..];
    }
    assert!(ids.windows(6).any(|ids| ids == [0, 8, 0x12, 1, 0x65, 0]));
    assert!(ids.windows(5).any(|ids| ids == [0, 0x12, 0x7f, 0x4e, 0]));
    let state = connection.bootstrap().gameplay().inventory_state();
    inject(
        &mut connection,
        &trace,
        0x12,
        &tool_click(state, 37, &[(37, false)], true),
        true,
    )?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .cursor()
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    let state = connection.bootstrap().gameplay().inventory_state();
    inject(
        &mut connection,
        &trace,
        0x12,
        &tool_click(state, 9, &[(9, true)], false),
        true,
    )?;
    assert!(connection.bootstrap().gameplay().host().cursor().is_none());
    assert_eq!(connection.bootstrap().gameplay().inventory_refusals(), 0);
    inject(&mut connection, &trace, 0x13, &[0], true)?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(0),
    )?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(9, -1, 8).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 5,
        }),
    )?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(BlockPos { x: 9, y: 0, z: 8 })
            .map_err(show)?,
        BlockState(9)
    );
    // A refused step requires the owned correction ACK before further actions.
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([15.0, 1.0, 8.5]),
            rotation: None,
            flags: 1,
        }),
    )?;
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("step correction")?;
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 90.0,
            pitch: 12.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    assert!(connection.bootstrap().ready_for_actions());
    let parts = connection.close_into_session_parts().map_err(show)?;
    let saved = SessionCustody::from_motion_parts(parts, ID);
    assert_eq!(saved.item_count(), 9); // eight material after placement + the tool
    let encoded = ironleaf_storage::playable::encode_playable_record(&record(&saved)?, LIMITS)
        .map_err(show)?;
    let decoded_record =
        ironleaf_storage::playable::decode_playable_record(&encoded, LIMITS).map_err(show)?;
    let restored = SessionCustody::from_record(&decoded_record, 1).map_err(show)?;
    let template = yard()?;
    let before = record(&restored)?;
    let resumed = crate::assembly::bootstrap_from_template(&restored, &template)?;
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        restored.resource_snapshot().cloned()
    );
    assert_eq!(record(&restored)?, before);
    assert_eq!(
        resumed.gameplay().host().motion_tick(),
        restored.resource_snapshot().map(|r| r.ground.tick)
    );
    assert!(!resumed.ready_for_actions());
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &restored.actor().inventory
    );
    Ok(())
}
#[test]
fn failed_transport_after_harvest_retains_world_tool_drop_and_source_budget() -> Result<(), String>
{
    let (mut c, t) = ready()?;
    send(&mut c, &t, ServerboundGameplay::SelectedSlot(1))?;
    send(&mut c, &t, action(0, 1)?)?;
    for _ in 0..10 {
        step(&mut c)?;
    }
    t.borrow_mut().input.push_back(frame(
        action(3, 2)?.id(),
        gameplay::encode_serverbound(
            &action(3, 2)?,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?
        .as_bytes(),
    )?);
    // Admit/commit the input transaction, then fail its first actual output write.
    for _ in 0..32 {
        c.poll().map_err(show)?;
        if !c.bootstrap().gameplay().host().ground_items().is_empty() {
            break;
        }
    }
    assert_eq!(c.bootstrap().gameplay().host().ground_items().len(), 1);
    t.borrow_mut().fail = true;
    assert!(c.poll().is_err());
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    let resources = saved.resource_snapshot().ok_or("resources")?;
    assert_eq!(
        (
            resources.ledger.material_budget,
            resources.ledger.spent_wear,
            resources.ground.entries.len()
        ),
        (791, 1, 1)
    );
    let decoded = decoded(&record(&saved)?)?;
    let resumed = crate::assembly::bootstrap_from_template(&decoded, &yard()?)?;
    assert_eq!(
        resumed.gameplay().host().ground_items(),
        resources.ground.entries
    );
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &decoded.actor().inventory
    );
    Ok(())
}
#[test]
fn store_binds_tool_source_and_refuses_mode_erasure_before_any_file_commit() -> Result<(), String> {
    let root = Root::new()?;
    let (mut store, reservation) = SessionStore::open(&root.path, None)
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    assert!(reservation.is_none());
    assert!(matches!(
        store.expected_resources,
        ResourceAuthority::Tool(_)
    ));
    assert_eq!(store.maximum_items, Some(792));
    let (_, legacy) = crate::assembly::assemble()?;
    assert_eq!(
        store.bind_resource_template(&legacy),
        Err(CustodyStoreError::Projection)
    );
    let failure = store
        .checkpoint(fresh_custody()?, deadline())
        .err()
        .ok_or("downgrade unexpectedly saved")?;
    assert_eq!(failure.error, CustodyStoreError::Record);
    assert!(failure.custody.is_some());
    root.no_checkpoint();
    Ok(())
}
#[test]
fn resource_motion_erasure_is_structurally_valid_but_rejected_with_all_custody_retained()
-> Result<(), String> {
    for tool_mode in [false, true] {
        let root = Root::new()?;
        let template = if tool_mode {
            yard()?
        } else {
            super::template()?
        };
        let (store, _) = SessionStore::open(&root.path, None)
            .map_err(show)?
            .prepare_bootstrap_reservation(&template)
            .map_err(show)?;
        let mut parts = template.into_session_parts().map_err(show)?;
        parts.motion = None;
        let erased = SessionCustody::from_motion_parts(parts, ID);
        let before = record(&erased)?;
        validate_playable_record(&before, LIMITS).map_err(show)?;
        assert!(matches!(
            ResourceAuthority::from_custody(&erased),
            ResourceAuthority::Unsupported
        ));
        let failure = store
            .checkpoint(erased, deadline())
            .err()
            .ok_or("erased motion was saved")?;
        assert_eq!(failure.error, CustodyStoreError::Record);
        assert_eq!(
            record(failure.custody.as_ref().ok_or("lost custody")?)?,
            before
        );
        assert!(failure.owner.as_ref().ok_or("lost writer")?.frozen);
        root.no_checkpoint();
    }
    Ok(())
}

fn ready_bootstrap(b: &mut CandidateBootstrap) -> Result<(), String> {
    while b.pop_output().is_some() {}
    b.trusted_payload(0x0b, &1f32.to_be_bytes()).map_err(show)?;
    b.trusted_payload(0x2c, &[]).map_err(show)?;
    let pending = b.gameplay().pending_teleport().ok_or("pending")?;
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
    b.trusted_payload(0, ack.as_bytes()).map_err(show)?;
    while b.pop_output().is_some() {}
    Ok(())
}
#[test]
fn exact_binary_motion_preset_restores_midair_tick_velocity_and_held_jump_without_regrant()
-> Result<(), String> {
    let (mut connection, trace) = ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    inject(&mut connection, &trace, 0x2b, &[16], true)?;
    step(&mut connection)?;
    let snapshot = connection
        .bootstrap()
        .gameplay()
        .host()
        .motion_snapshot()
        .ok_or("motion")?;
    assert_eq!(snapshot.position[1], 1.4199999868869781);
    assert!(!snapshot.grounded);
    assert!(snapshot.jump_held);
    let saved =
        SessionCustody::from_motion_parts(connection.close_into_session_parts().map_err(show)?, ID);
    let restored = decoded(&record(&saved)?)?;
    let mut b = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
    assert_eq!(b.gameplay().host().motion_snapshot(), Some(snapshot));
    assert_eq!(b.gameplay().host().motion_tick(), Some(1));
    ready_bootstrap(&mut b)?;
    assert_eq!(b.gameplay().host().motion_snapshot(), Some(snapshot));
    assert_eq!(b.gameplay().host().motion_tick(), Some(1));
    b.tick().map_err(show)?;
    let next = b.gameplay().host().motion_snapshot().ok_or("motion")?;
    assert!(next.position[1] > snapshot.position[1]);
    assert!(next.position[1] < snapshot.position[1] + 0.41999998688697815);
    assert_eq!(b.gameplay().host().motion_tick(), Some(2));
    assert_eq!(
        b.gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ground
            .tick,
        2
    );
    assert_eq!(
        b.gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ledger
            .spent_wear,
        0
    );
    Ok(())
}
#[cfg(unix)]
#[test]
fn unix_real_tool_checkpoint_reopen_pending_drop_grown_inventory_and_failed_temp_are_coherent()
-> Result<(), String> {
    let root = Root::new()?;
    let (store, _) = SessionStore::open(&root.path, None)
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    let (mut c, t) = ready()?;
    mine(&mut c, &t)?;
    let before = SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
    assert_eq!(before.item_count(), 9);
    let expected = record(&before)?;
    let first = store.checkpoint(before, deadline()).map_err(show)?;
    assert_eq!(first.generation, 1);
    assert_eq!(record(&first.custody)?, expected);
    drop(first);
    let (store, reservation) = SessionStore::open(&root.path, Some(1))
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    let mut b = reservation.ok_or("missing saved projection")?;
    assert_eq!(b.gameplay().host().ground_items().len(), 1);
    assert_eq!(
        b.gameplay().host().actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    assert_eq!(
        b.gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ground
            .tick,
        10
    );
    ready_bootstrap(&mut b)?;
    for _ in 0..12 {
        b.tick().map_err(show)?;
        while b.pop_output().is_some() {}
    }
    let grown = custody(b)?;
    assert_eq!(grown.item_count(), 10);
    assert!(
        grown
            .resource_snapshot()
            .ok_or("resources")?
            .ground
            .entries
            .is_empty()
    );
    assert_eq!(
        grown.resource_snapshot().ok_or("resources")?.ground.tick,
        20
    );
    let second = store.checkpoint(grown, deadline()).map_err(show)?;
    assert_eq!(second.generation, 2);
    let expected = record(&second.custody)?;
    let file_before = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
    drop(second);
    let (store, reservation) = SessionStore::open(&root.path, Some(2))
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    let candidate = custody(reservation.ok_or("second projection")?)?;
    assert_eq!(record(&candidate)?, expected);
    fs::write(
        root.path.join("playable.ilpf.tmp"),
        b"owned failure sentinel",
    )
    .map_err(show)?;
    let failure = store
        .checkpoint(candidate, deadline())
        .err()
        .ok_or("temp collision unexpectedly saved")?;
    assert_eq!(failure.error, CustodyStoreError::Save);
    assert!(failure.owner.as_ref().ok_or("lost writer")?.frozen);
    assert_eq!(
        record(failure.custody.as_ref().ok_or("lost custody")?)?,
        expected
    );
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        file_before
    );
    assert_eq!(
        fs::read(root.path.join("playable.ilpf.tmp")).map_err(show)?,
        b"owned failure sentinel"
    );
    Ok(())
}
