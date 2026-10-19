//! Original bounded transport fixtures. Real trace discloses no action substatus.
use super::*;
use ironleaf_java::gameplay::{PlayerAction, ServerboundGameplay};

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
fn action(status: u8, seq: i32) -> Result<Vec<u8>, String> {
    let value = ServerboundGameplay::Action(PlayerAction {
        action: status,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        sequence: seq,
    });
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    if seq == 0 || seq == 1 {
        assert_eq!(payload.as_bytes().len(), 11);
    }
    wire(value.id(), payload.as_bytes())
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
fn positive_start_then_unsequenced_abort_regression() -> Result<(), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, action(0, 1)?)?;
    send(&mut c, &t, action(2, 0)?)?;
    assert!(!c.is_closed());
    assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
    assert_eq!(c.bootstrap().gameplay().host().editor().revision(), 0);
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

fn revision(c: &BoundedConnection<Script>) -> u64 {
    c.bootstrap().gameplay().host().editor().revision()
}
fn count(c: &BoundedConnection<Script>) -> Result<u32, String> {
    Ok(c.bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()[0]
        .ok_or("stack")?
        .count())
}
#[test]
fn zero_control_actions_preserve_predicted_receipt_and_model() -> Result<(), String> {
    for status in [1, 2, 4, 5, 6, 7, 8] {
        let (mut c, t) = ready()?;
        send(&mut c, &t, action(0, 1)?)?;
        let inputs = c.bootstrap().gameplay().accepted_inputs();
        send(&mut c, &t, action(status, 0)?)?;
        assert!(!c.is_closed(), "status{status}");
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().selected(), 0);
        assert_eq!(c.bootstrap().gameplay().accepted_inputs(), inputs + 1);
        assert_eq!(
            c.bootstrap().gameplay().inventory_state(),
            if status >= 4 { 1 } else { 0 }
        );
        // A fresh predicted START2 remains valid; control0 cannot reset or advance
        // the prediction high-water. STOP3 completes the authoritative attempt.
        send(&mut c, &t, action(0, 2)?)?;
        send(&mut c, &t, action(3, 3)?)?;
        assert_eq!(revision(&c), 1);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(3));
        assert_eq!(count(&c)?, 8);
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
#[test]
fn zero_direction_preserves_attempt_and_zero_abort_cancels_it() -> Result<(), String> {
    for (status, expected) in [(1, 1), (2, 0)] {
        let (mut c, t) = ready()?;
        send(&mut c, &t, action(0, 1)?)?;
        send(&mut c, &t, action(status, 0)?)?;
        send(&mut c, &t, action(3, 2)?)?;
        assert_eq!(revision(&c), expected);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(2));
        assert_eq!(count(&c)?, 8);
        c.close();
    }
    Ok(())
}
#[test]
fn unsequenced_controls_cannot_reset_highwater_or_authorize_zero_prediction() -> Result<(), String>
{
    for (status, seq) in [(0, 0), (3, 0), (0, 1), (3, 1)] {
        let (mut c, t) = ready()?;
        send(&mut c, &t, action(0, 1)?)?;
        send(&mut c, &t, action(2, 0)?)?;
        t.borrow_mut().injected.push_back(action(status, seq)?);
        let mut refused = false;
        for _ in 0..24 {
            if let Err(e) = c.poll() {
                assert_eq!(e.category(), "play-sequence-stale");
                refused = true;
                break;
            }
        }
        assert!(refused && c.is_closed());
        assert_eq!(revision(&c), 0);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
fn movement(position: [f64; 3]) -> Result<Vec<u8>, String> {
    let m = ServerboundGameplay::Move(ironleaf_java::gameplay::Movement {
        position: Some(position),
        rotation: Some([45.0, 0.0]),
        flags: 1,
    });
    let p = ironleaf_java::gameplay::encode_serverbound(
        &m,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    wire(m.id(), p.as_bytes())
}
#[test]
fn correction_ack_then_dig_controls_and_reconciliation_flow() -> Result<(), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, movement([12.0, 1.0, 8.0])?)?; // Step exceeds existing bound.
    let pending = c
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("correction")?;
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
    let ack = ironleaf_java::teleport::encode_accept(
        ironleaf_java::teleport::TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: pending.rotation()[0],
            pitch: pending.rotation()[1],
        },
        ironleaf_java::teleport::TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    send(&mut c, &t, wire(0, ack.as_bytes())?)?;
    assert!(c.bootstrap().gameplay().pending_teleport().is_none());
    send(&mut c, &t, movement([8.1, 1.0, 8.0])?)?;
    send(&mut c, &t, action(0, 1)?)?;
    send(&mut c, &t, action(1, 0)?)?;
    send(&mut c, &t, action(2, 0)?)?;
    send(&mut c, &t, action(0, 2)?)?;
    for status in [4, 5, 6, 7, 8] {
        send(&mut c, &t, action(status, 0)?)?;
    }
    send(&mut c, &t, action(3, 3)?)?;
    assert_eq!(revision(&c), 1);
    assert_eq!(count(&c)?, 8);
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.1, 1.0, 8.0]);
    assert_eq!(c.bootstrap().gameplay().inventory_state(), 5);
    c.tick().map_err(show)?;
    for _ in 0..24 {
        c.poll().map_err(show)?;
    }
    assert_eq!(c.bootstrap().gameplay().pending_ack(), None);
    assert!(!c.is_closed());
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
#[test]
fn control_action_all_frame_splits_and_byte_fragments_preserve_custody() -> Result<(), String> {
    for split in 1..=13 {
        let (mut c, t) = ready()?;
        send(&mut c, &t, action(0, 1)?)?;
        for status in [1, 2, 4, 5, 6, 7, 8] {
            let frame = action(status, 0)?;
            let at = split.min(frame.len());
            send(&mut c, &t, frame[..at].to_vec())?;
            if at < frame.len() {
                send(&mut c, &t, frame[at..].to_vec())?;
            }
            assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
            assert_eq!(revision(&c), 0);
        }
        send(&mut c, &t, action(0, 2)?)?;
        for byte in action(3, 3)? {
            send(&mut c, &t, vec![byte])?;
        }
        assert_eq!(revision(&c), 1);
        assert_eq!(count(&c)?, 8);
        c.close();
    }
    Ok(())
}
#[test]
fn malformed_control_action_bodies_refuse_without_partial_effect() -> Result<(), String> {
    let valid = action(2, 0)?;
    // Frame length and packet ID are one byte in this original fixture.
    let body = &valid[2..];
    assert_eq!(body.len(), 11);
    let mut malformed = vec![
        body[..10].to_vec(),
        {
            let mut b = body.to_vec();
            b.push(0);
            b
        },
        {
            let mut b = body.to_vec();
            b[0] = 9;
            b
        },
    ];
    let mut negative = body[..10].to_vec();
    negative.extend([255, 255, 255, 255, 15]);
    malformed.push(negative);
    let mut noncanonical = body[..10].to_vec();
    noncanonical.extend([128, 0]);
    malformed.push(noncanonical);
    for payload in malformed {
        let (mut c, t) = ready()?;
        send(&mut c, &t, action(0, 1)?)?;
        let frame = wire(0x29, &payload)?;
        for byte in &frame[..frame.len() - 1] {
            send(&mut c, &t, vec![*byte])?;
            assert_eq!(revision(&c), 0);
        }
        t.borrow_mut()
            .injected
            .push_back(vec![frame[frame.len() - 1]]);
        let mut refused = false;
        for _ in 0..24 {
            if c.poll().is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused && c.is_closed());
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
        assert_eq!(c.bootstrap().gameplay().inventory_state(), 0);
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn zero_abort_cannot_cancel_or_retarget_another_attempt() -> Result<(), String> {
    for status in [1, 2] {
        let (mut c, t) = ready()?;
        send(&mut c, &t, action(0, 1)?)?;
        let value = ServerboundGameplay::Action(PlayerAction {
            action: status,
            packed_position: ironleaf_java::packed_position::pack(10, 0, 8).map_err(show)?,
            face: 1,
            sequence: 0,
        });
        let p = ironleaf_java::gameplay::encode_serverbound(
            &value,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        send(&mut c, &t, wire(value.id(), p.as_bytes())?)?;
        assert_eq!(revision(&c), 0);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
        send(&mut c, &t, action(3, 2)?)?;
        assert_eq!(revision(&c), 1);
        assert_eq!(count(&c)?, 8);
        c.close();
    }
    Ok(())
}

#[test]
fn movement_correction_records_restriction_without_granting_jump_or_speed() -> Result<(), String> {
    use crate::gameplay_slice::MovementRefusal;
    for (position, expected) in [
        ([8.0, 1.25, 8.0], MovementRefusal::GroundHeight),
        ([12.0, 1.0, 8.0], MovementRefusal::StepLimit),
    ] {
        let (mut c, t) = ready()?;
        assert_eq!(c.diagnostics().last_movement_refusal, None);
        send(&mut c, &t, movement(position)?)?;
        assert_eq!(c.diagnostics().last_movement_refusal, Some(expected));
        assert!(!c.observation().ready_for_actions);
        assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert!(c.bootstrap().gameplay().pending_teleport().is_some());
        c.close();
    }
    Ok(())
}

#[test]
fn zero_abort_during_position_correction_regression() -> Result<(), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, action(0, 1)?)?;
    send(&mut c, &t, movement([12.0, 1.0, 8.0])?)?;
    let pending = c
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("correction")?;
    assert!(!c.observation().ready_for_actions);
    send(&mut c, &t, action(2, 0)?)?;
    assert_eq!(c.bootstrap().gameplay().pending_teleport(), Some(pending));
    assert!(!c.observation().ready_for_actions);
    assert_eq!(revision(&c), 0);
    assert_eq!(count(&c)?, 8);
    assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
    c.close();
    Ok(())
}

fn correcting() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, action(0, 1)?)?;
    send(&mut c, &t, movement([12.0, 1.0, 8.0])?)?;
    assert!(c.diagnostics().loaded && c.diagnostics().batch_received);
    assert!(!c.observation().ready_for_actions);
    Ok((c, t))
}
fn correction_ack(c: &BoundedConnection<Script>, id_offset: i32) -> Result<Vec<u8>, String> {
    let pending = c
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("pending")?;
    let payload = ironleaf_java::teleport::encode_accept(
        ironleaf_java::teleport::TeleportAccept {
            id: pending.id() + id_offset,
            position: pending.position(),
            yaw: pending.rotation()[0],
            pitch: pending.rotation()[1],
        },
        ironleaf_java::teleport::TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    wire(0, payload.as_bytes())
}
#[test]
fn safe_zero_controls_during_correction_preserve_gate_and_quotas() -> Result<(), String> {
    for status in [1, 2, 4, 5, 6, 7, 8] {
        let (mut c, t) = correcting()?;
        let pending = c.bootstrap().gameplay().pending_teleport();
        let inputs = c.bootstrap().gameplay().accepted_inputs();
        let actions = c.observation().actions;
        send(&mut c, &t, action(status, 0)?)?;
        assert!(!c.observation().ready_for_actions);
        assert_eq!(c.bootstrap().gameplay().pending_teleport(), pending);
        assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
        assert_eq!(c.bootstrap().gameplay().accepted_inputs(), inputs + 1);
        assert_eq!(c.observation().actions, actions + 1);
        assert_eq!(
            c.bootstrap().gameplay().inventory_state(),
            if status >= 4 { 1 } else { 0 }
        );
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
#[test]
fn correction_abort_then_ack_coalesced_at_every_split_preserves_cancellation() -> Result<(), String>
{
    for split in 0..=49 {
        let (mut c, t) = correcting()?;
        let mut frames = action(2, 0)?;
        frames.extend(correction_ack(&c, 0)?);
        assert!(frames.len() <= 49);
        let at = split.min(frames.len());
        if at > 0 {
            send(&mut c, &t, frames[..at].to_vec())?;
        }
        if at < frames.len() {
            send(&mut c, &t, frames[at..].to_vec())?;
        }
        assert!(c.observation().ready_for_actions);
        assert!(c.bootstrap().gameplay().pending_teleport().is_none());
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
        // ACK restores readiness, never the canceled attempt. A finish alone
        // must refuse; a subsequent fresh START/STOP is the only model effect.
        send(&mut c, &t, action(3, 2)?)?;
        assert_eq!(revision(&c), 0);
        send(&mut c, &t, action(0, 3)?)?;
        send(&mut c, &t, action(3, 4)?)?;
        assert_eq!(revision(&c), 1);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(4));
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
#[test]
fn zero_abort_does_not_authorize_wrong_correction_ack() -> Result<(), String> {
    let (mut c, t) = correcting()?;
    send(&mut c, &t, action(2, 0)?)?;
    let pending = c.bootstrap().gameplay().pending_teleport();
    t.borrow_mut().injected.push_back(correction_ack(&c, 1)?);
    let mut refused = false;
    for _ in 0..24 {
        if c.poll().is_err() {
            refused = true;
            break;
        }
    }
    assert!(refused && c.is_closed());
    assert_eq!(revision(&c), 0);
    assert_eq!(count(&c)?, 8);
    assert_eq!(c.bootstrap().gameplay().pending_teleport(), pending);
    assert!(!c.observation().ready_for_actions);
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
#[test]
fn correction_gate_rejects_new_prediction_place_and_item_use() -> Result<(), String> {
    let place = ServerboundGameplay::UseItemOn(ironleaf_java::gameplay::UseItemOn {
        hand: 0,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence: 2,
    });
    let p = ironleaf_java::gameplay::encode_serverbound(
        &place,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    let mut use_item = vec![0, 2];
    use_item.extend(0_f32.to_be_bytes());
    use_item.extend(0_f32.to_be_bytes());
    for frame in [
        action(0, 2)?,
        action(3, 2)?,
        action(2, 2)?,
        wire(place.id(), p.as_bytes())?,
        wire(0x43, &use_item)?,
    ] {
        let (mut c, t) = correcting()?;
        let pending = c.bootstrap().gameplay().pending_teleport();
        t.borrow_mut().injected.push_back(frame);
        let mut refused = false;
        for _ in 0..24 {
            if c.poll().is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused && c.is_closed());
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().inventory_state(), 0);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
        assert_eq!(c.bootstrap().gameplay().pending_teleport(), pending);
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
#[test]
fn zero_controls_cannot_bypass_initial_loaded_and_batch_requirements() -> Result<(), String> {
    for status in [1, 2, 4, 5, 6, 7, 8] {
        let (mut c, t) =
            bounded_owner(action(status, 0)?, Instant::now() + Duration::from_secs(78))?;
        let mut refused = false;
        for _ in 0..256 {
            if c.poll().is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused && c.is_closed());
        assert!(!c.diagnostics().loaded);
        assert!(!c.diagnostics().batch_received);
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().inventory_state(), 0);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), None);
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn correction_controls_never_grant_interleaved_movement_or_partial_payloads() -> Result<(), String>
{
    let (mut c, t) = correcting()?;
    let pending = c.bootstrap().gameplay().pending_teleport();
    send(&mut c, &t, action(2, 0)?)?;
    send(&mut c, &t, movement([8.1, 1.0, 8.0])?)?;
    assert_eq!(c.bootstrap().gameplay().pending_teleport(), pending);
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
    assert_eq!(c.bootstrap().gameplay().rotation(), [0.0, 0.0]);
    assert!(!c.observation().ready_for_actions);
    assert_eq!(revision(&c), 0);
    assert_eq!(count(&c)?, 8);
    c.close();
    for trailing in [false, true] {
        let (mut c, t) = correcting()?;
        let pending = c.bootstrap().gameplay().pending_teleport();
        let original = action(2, 0)?;
        let mut payload = original[2..].to_vec();
        if trailing {
            payload.push(0);
        } else {
            payload.pop();
        }
        let frame = wire(0x29, &payload)?;
        for byte in &frame[..frame.len() - 1] {
            send(&mut c, &t, vec![*byte])?;
        }
        t.borrow_mut()
            .injected
            .push_back(vec![frame[frame.len() - 1]]);
        let mut refused = false;
        for _ in 0..24 {
            if c.poll().is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused && c.is_closed());
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().pending_teleport(), pending);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), Some(1));
    }
    Ok(())
}

#[test]
fn zero_controls_before_initial_position_ack_cannot_start_play_or_spend_actions()
-> Result<(), String> {
    for status in [2, 4] {
        let mut incoming = wire(0x0b, &1_f32.to_be_bytes())?;
        incoming.extend(wire(0x2c, &[])?);
        incoming.extend(action(status, 0)?);
        let (mut c, t) = bounded_owner(incoming, Instant::now() + Duration::from_secs(78))?;
        let mut refused = false;
        for _ in 0..256 {
            match c.poll() {
                Err(DiagnosticError::Bootstrap(
                    crate::candidate_bootstrap::BootstrapError::LoadingPending,
                )) => {
                    refused = true;
                    break;
                }
                Err(e) => return Err(format!("wrong initial refusal: {e:?}")),
                Ok(_) => {}
            }
        }
        assert!(refused && c.is_closed());
        assert!(c.diagnostics().loaded && c.diagnostics().batch_received);
        assert!(!c.observation().ready_for_actions);
        assert!(!c.observation().play_started);
        assert_eq!(c.observation().actions, 0);
        assert_eq!(t.borrow().play, 0);
        assert_eq!(t.borrow().actions, 0);
        assert_eq!(revision(&c), 0);
        assert_eq!(count(&c)?, 8);
        assert_eq!(c.bootstrap().gameplay().inventory_state(), 0);
        assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 0);
        assert_eq!(c.bootstrap().gameplay().pending_ack(), None);
        assert!(c.bootstrap().gameplay().pending_teleport().is_some());
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
