//! Original scripted wire flow; no account, reference client, socket or native execution.
use super::*;

fn wire(id: i32, payload: &[u8]) -> Result<Vec<u8>, String> {
    encode_uncompressed(
        id,
        payload,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)
}
fn send(
    c: &mut BoundedConnection<Script>,
    t: &Rc<RefCell<Trace>>,
    bytes: Vec<u8>,
) -> Result<(), String> {
    t.borrow_mut().injected.push_back(bytes);
    for _ in 0..24 {
        c.poll().map_err(show)?;
    }
    Ok(())
}

#[test]
fn command_after_484_actions_regression() -> Result<(), String> {
    let (mut c, t) = ready()?;
    for n in 1..=484_u64 {
        set_time(&mut c, n * 10_000_000);
        send(&mut c, &t, tick_frame())?;
    }
    // Synthetic payload for the observed packet ID/length. The real trace did
    // not disclose payload bytes. Following movement and tick yield 34 bytes.
    let mut incoming = wire(42, &[1, 1, 0])?;
    incoming.extend(wire(0x1e, &[0; 25])?);
    incoming.extend(tick_frame());
    assert_eq!(incoming.len(), 34);
    t.borrow_mut().injected.push_back(incoming);
    // Only dispatch command: the following deliberately synthetic movement is
    // not a gameplay expectation or a claim about undisclosed real trace bytes.
    for _ in 0..4 {
        c.poll().map_err(show)?;
        if c.observation().actions > 484 {
            break;
        }
    }
    assert!(!c.is_closed());
    assert_eq!(c.observation().actions, 485);
    assert_eq!(
        c.diagnostics().last_frame,
        Some(InboundFrameMetadata {
            configuration: false,
            id: 42,
            payload_bytes: 3
        })
    );
    assert_eq!(c.diagnostics().budget, None);
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
    c.close();
    Ok(())
}

fn gameplay_frame(value: ironleaf_java::gameplay::ServerboundGameplay) -> Result<Vec<u8>, String> {
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    wire(value.id(), payload.as_bytes())
}
fn action(status: u8, seq: i32) -> Result<Vec<u8>, String> {
    gameplay_frame(ironleaf_java::gameplay::ServerboundGameplay::Action(
        ironleaf_java::gameplay::PlayerAction {
            action: status,
            packed_position: ironleaf_java::packed_position::pack(9, 1, 8).map_err(show)?,
            face: 1,
            sequence: seq,
        },
    ))
}
fn normal_frames() -> Result<Vec<Vec<u8>>, String> {
    use ironleaf_java::gameplay::{Movement, ServerboundGameplay, UseItemOn};
    let mut chat = vec![0x31; 16];
    chat.extend(0_i64.to_be_bytes());
    chat.extend([1, 0x41, 1, 0x52]); // Opaque notification, no chat identity.
    let mut out = vec![
        wire(
            0x0e,
            &[5, b'e', b'n', b'_', b'u', b's', 8, 2, 1, 127, 1, 0, 1, 2],
        )?,
        wire(0x0a, &chat)?,
        wire(0x2b, &[0x60])?, // Sneak+sprint input remains advisory.
        wire(42, &[1, 1, 0])?,
        wire(42, &[1, 2, 0])?,
        wire(0x28, &[0])?,
        wire(0x2f, &[0, 1, 0])?,
    ];
    for (position, rotation) in [
        (Some([8.01, 1.0, 8.0]), None),
        (Some([8.02, 1.0, 8.0]), Some([45.0, 10.0])),
        (None, Some([90.0, 0.0])),
        (None, None),
    ] {
        out.push(gameplay_frame(ServerboundGameplay::Move(Movement {
            position,
            rotation,
            flags: 1,
        }))?);
    }
    out.push(wire(0x2e, &[])?); // Empty Punch; grants no entity interaction.
    out.push(gameplay_frame(ServerboundGameplay::SelectedSlot(1))?);
    out.push(gameplay_frame(ServerboundGameplay::SelectedSlot(0))?);
    out.push(gameplay_frame(ServerboundGameplay::UseItemOn(UseItemOn {
        hand: 0,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence: 1,
    }))?);
    // Start/change direction/abort preserves world; subsequent start/stop commits.
    for (status, seq) in [(0, 2), (1, 3), (2, 4), (0, 5), (3, 6)] {
        out.push(action(status, seq)?);
    }
    let mut use_item = vec![0, 7];
    use_item.extend(0_f32.to_be_bytes());
    use_item.extend(0_f32.to_be_bytes());
    out.push(wire(0x43, &use_item)?);
    for (status, seq) in [(4, 8), (5, 9), (6, 10), (7, 11), (8, 12)] {
        out.push(action(status, seq)?);
    }
    // ContainerClose carries canonical VarInt ID0. Closing changes no items.
    out.push(wire(0x12, &[0, 1, 0, 36, 0, 0, 0, 0])?); // Click slot36: prediction refused and reconciled.
    out.push(wire(0x13, &[0])?);
    out.push(tick_frame());
    Ok(out)
}
fn assert_final(c: &BoundedConnection<Script>) -> Result<(), String> {
    let g = c.bootstrap().gameplay();
    assert_eq!(g.host().position(), [8.02, 1.0, 8.0]);
    assert_eq!(g.rotation(), [90.0, 0.0]);
    assert_eq!(g.selected(), 0);
    assert_eq!(g.host().editor().revision(), 2);
    assert_eq!(
        g.host()
            .editor()
            .block(ironleaf_model::BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(
        g.host().actor().map_err(show)?.inventory.slots()[0]
            .ok_or("stack")?
            .count(),
        7
    );
    assert_eq!(g.inventory_state(), 9);
    assert!(c.observation().ready_for_actions && c.observation().play_started);
    assert!(!c.is_closed());
    Ok(())
}
#[test]
fn configuration_loading_normal_actions_reconcile_and_terminal_flow() -> Result<(), String> {
    // ready() drives actual ConfigurationExchange known-packs/finish and bounded
    // bootstrap/batch/loaded/teleport. No authentication receipt is fabricated.
    let (mut c, t) = ready()?;
    let baseline_actions = c.observation().actions;
    let write_start = t.borrow().writes.len();
    for frame in normal_frames()? {
        send(&mut c, &t, frame)?;
    }
    assert_final(&c)?;
    assert!(c.observation().actions >= baseline_actions + 25);
    // Read-only refusals must emit authoritative inventory, not silently swallow.
    let output = t.borrow().writes[write_start..].to_vec();
    let mut rest = output.as_slice();
    let mut snapshots = 0;
    while !rest.is_empty() {
        let packet = ironleaf_wire::frame::decode_uncompressed(
            rest,
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("partial outbound frame")?;
        if packet.id == 0x12 {
            let decoded = ironleaf_java::gameplay_inventory::decode_inventory_payload(
                packet.id,
                packet.payload,
                InventoryLimits {
                    maximum_payload_bytes: 512,
                },
            )
            .map_err(show)?;
            if let ironleaf_java::gameplay_inventory::InventoryPayload::Content(content) = decoded {
                assert_eq!(content.state_id, snapshots + 2);
                assert_eq!(content.slots[36].ok_or("authoritative stack")?.count, 7);
                assert!(
                    content
                        .slots
                        .iter()
                        .enumerate()
                        .all(|(i, s)| i == 36 || s.is_none())
                );
                snapshots += 1;
            } else {
                return Err("wrong snapshot".into());
            }
        }
        rest = &rest[packet.consumed..];
    }
    assert!(
        snapshots >= 7,
        "UseItem,5 item actions and click must reconcile"
    );
    c.tick().map_err(show)?;
    for _ in 0..24 {
        c.poll().map_err(show)?;
    }
    assert_eq!(c.bootstrap().gameplay().pending_ack(), None);
    set_time(&mut c, 6_000_000_000);
    for _ in 0..16 {
        c.poll().map_err(show)?;
    }
    assert_eq!(c.inner.core.control.issued(), 1);
    send(&mut c, &t, wire(0x1c, &1_i64.to_be_bytes())?)?;
    assert_eq!(c.inner.core.control.accepted(), 1);
    for _ in 0..128 {
        if matches!(
            c.poll_quiesce().map_err(show)?,
            DiagnosticProgress::Quiesced
        ) {
            break;
        }
    }
    let payload = ironleaf_java::play_disconnect::encode_literal("Private playtest finished")
        .map_err(show)?;
    assert!(
        c.poll_shutdown_frame(&wire(ironleaf_java::play_disconnect::PACKET_ID, &payload)?)
            .map_err(show)?
    );
    assert!(c.is_closed());
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
#[test]
fn normal_flow_all_payload_byte_fragmentation_preserves_results() -> Result<(), String> {
    let (mut c, t) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(78),
    )?;
    let transport = c.inner.core.transport.as_mut().ok_or("transport")?;
    transport.input = transport
        .input
        .drain(..)
        .flatten()
        .map(|b| vec![b])
        .collect();
    for _ in 0..1024 {
        c.poll().map_err(show)?;
        if c.observation().play_started {
            break;
        }
    }
    assert!(c.observation().ready_for_actions);
    for frame in normal_frames()? {
        for byte in frame {
            send(&mut c, &t, vec![byte])?;
        }
    }
    assert_final(&c)?;
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
#[test]
fn normal_flow_every_frame_split_preserves_results() -> Result<(), String> {
    let frames = normal_frames()?;
    for split in 1..=33 {
        let (mut c, t) = ready()?;
        for frame in &frames {
            let at = split.min(frame.len());
            send(&mut c, &t, frame[..at].to_vec())?;
            if at < frame.len() {
                send(&mut c, &t, frame[at..].to_vec())?;
            }
        }
        assert_final(&c)?;
        c.close();
    }
    Ok(())
}
#[test]
fn malformed_flow_controls_refuse_without_world_or_inventory_authority() -> Result<(), String> {
    let mut malformed = vec![
        (42, vec![]),
        (42, vec![1, 7, 0]),
        (42, vec![2, 1, 0]),
        (0x28, vec![2]),
        (0x2f, vec![0, 2, 0]),
        (42, vec![1, 1]),
        (42, vec![1, 1, 0, 0]),
        (42, vec![1, 0x81, 0, 0]),
        (0x2e, vec![0]),
        (0x13, vec![]),
        (0x13, vec![0x80, 0]),
        (0x2b, vec![0x80]),
        (0x2b, vec![0, 0]),
        (0x43, vec![0, 1]),
        (0x12, vec![0, 0, 0, 36, 0, 0, 0]),
        (0x12, vec![0, 0, 0, 36, 0, 0, 0, 2]),
    ];
    let mut nonfinite = vec![0, 1];
    nonfinite.extend(f32::NAN.to_be_bytes());
    nonfinite.extend(0_f32.to_be_bytes());
    malformed.push((0x43, nonfinite));
    for (id, payload) in malformed {
        let (mut c, t) = ready()?;
        t.borrow_mut().injected.push_back(wire(id, &payload)?);
        let mut refused = false;
        for _ in 0..32 {
            if c.poll().is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused, "packet {id:x} {payload:?}");
        assert!(c.is_closed());
        assert_eq!(c.bootstrap().gameplay().host().editor().revision(), 0);
        assert_eq!(c.bootstrap().gameplay().inventory_state(), 0);
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn advisory_controls_cannot_finish_loading_or_authorize_actions() -> Result<(), String> {
    let mut incoming = wire(42, &[1, 1, 0])?;
    incoming.extend(wire(0x2b, &[0x60])?);
    incoming.extend(wire(0x2e, &[])?);
    incoming.extend(wire(0x28, &[0])?);
    incoming.extend(wire(0x2f, &[0, 1, 0])?);
    let (mut c, t) = bounded_owner(incoming, Instant::now() + Duration::from_secs(78))?;
    for _ in 0..128 {
        c.poll().map_err(show)?;
    }
    assert!(!c.observation().ready_for_actions);
    assert!(!c.observation().play_started);
    assert!(!c.diagnostics().loaded);
    assert!(!c.diagnostics().batch_received);
    assert_eq!(c.observation().actions, 0);
    assert_eq!(c.bootstrap().gameplay().host().editor().revision(), 0);
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn fragmented_invalid_item_use_has_no_partial_effect() -> Result<(), String> {
    let (mut c, t) = ready()?;
    let mut body = vec![0, 1];
    body.extend(f32::NAN.to_be_bytes());
    body.extend(0_f32.to_be_bytes());
    let packet = wire(0x43, &body)?;
    for byte in &packet[..packet.len() - 1] {
        send(&mut c, &t, vec![*byte])?;
        assert_eq!(c.bootstrap().gameplay().inventory_state(), 0);
        assert_eq!(c.bootstrap().gameplay().host().editor().revision(), 0);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), None);
    }
    t.borrow_mut()
        .injected
        .push_back(vec![packet[packet.len() - 1]]);
    let mut refused = false;
    for _ in 0..16 {
        if c.poll().is_err() {
            refused = true;
            break;
        }
    }
    assert!(refused && c.is_closed());
    assert_eq!(c.bootstrap().gameplay().inventory_state(), 0);
    assert_eq!(c.bootstrap().gameplay().host().editor().revision(), 0);
    assert_eq!(c.bootstrap().gameplay().pending_ack(), None);
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
