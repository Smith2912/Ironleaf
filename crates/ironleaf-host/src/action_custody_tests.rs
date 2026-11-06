//! Original bounded transport fixtures. Real trace discloses no action substatus.
use super::*;
use ironleaf_integration::fractional_survival::FractionalSessionParts;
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

fn click_frame(state: i32, slot: i16, button: u8, mode: u8) -> Result<Vec<u8>, String> {
    let (bytes, n) = ironleaf_wire::primitive::encode_varint(state);
    let mut body = vec![0];
    body.extend_from_slice(&bytes[..n]);
    body.extend_from_slice(&slot.to_be_bytes());
    body.extend([button, mode, 0, 0]);
    wire(0x12, &body)
}
fn total_items(c: &BoundedConnection<Script>) -> Result<u32, String> {
    let g = c.bootstrap().gameplay();
    Ok(g.host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .flatten()
        .map(|s| s.count())
        .sum::<u32>()
        + g.host().cursor().map_or(0, |s| s.count()))
}
fn ready_custody() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    ready_custody_mode(false)
}
fn ready_custody_mode(
    motion_mode: bool,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let legacy = host()?;
    let context = legacy.context();
    let FractionalSessionParts {
        editor,
        mut actor,
        cursor,
        motion,
        resources: _,
    } = legacy.into_motion_session_parts().map_err(show)?;
    assert!(motion.is_none());
    assert_eq!(cursor.cursor(), None);
    let mut inventory = ironleaf_sim::inventory::Inventory::new(41, 41, 8).map_err(show)?;
    for (slot, stack) in actor.inventory.slots().iter().copied().enumerate() {
        inventory.set_slot(slot, stack).map_err(show)?;
    }
    actor.inventory = inventory;
    let mut host =
        SliceHost::new_player_custody((editor, actor), context, BlockState(9), ItemId(23))
            .map_err(show)?
            .with_policy(SessionPolicy::Railway60)
            .map_err(show)?;
    let build = if motion_mode {
        host.enable_motion(
            ironleaf_sim::player_motion::MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?,
        )
        .map_err(show)?;
        CandidateBootstrap::new_motion
    } else {
        CandidateBootstrap::new
    };
    let bootstrap = build(
        host,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
    )
    .map_err(show)?;
    let trace = Rc::new(RefCell::new(Trace::default()));
    let transport = Script {
        trace: trace.clone(),
        input: vec![vec![2, 7, 0], vec![1, 3], controls_and_actions(0)?].into(),
        write_cap: 4096,
        bad_write: false,
    };
    let mut connection = BoundedConnection::new_bounded(
        transport,
        exchange()?,
        bootstrap,
        Instant::now() + Duration::from_secs(78),
    )
    .map_err(show)?;
    for _ in 0..512 {
        connection.poll().map_err(show)?;
        if connection.observation().play_started {
            break;
        }
    }
    assert!(connection.observation().play_started && connection.observation().ready_for_actions);
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .len(),
        41
    );
    Ok((connection, trace))
}

fn custody_frame(
    state: i32,
    slot: i16,
    button: u8,
    mode: u8,
    changes: &[(i16, u8)],
    carried: u8,
) -> Result<Vec<u8>, String> {
    fn stack(body: &mut Vec<u8>, count: u8) {
        if count == 0 {
            body.push(0);
        } else {
            body.extend([1, 1, count, 0, 0]);
        }
    }
    let mut body = vec![0];
    let (encoded, length) = ironleaf_wire::primitive::encode_varint(state);
    body.extend_from_slice(&encoded[..length]);
    body.extend_from_slice(&slot.to_be_bytes());
    body.extend([button, mode, changes.len() as u8]);
    for (slot, count) in changes {
        body.extend_from_slice(&slot.to_be_bytes());
        stack(&mut body, *count);
    }
    stack(&mut body, carried);
    wire(0x12, &body)
}

fn motion_codec_frame(value: ServerboundGameplay) -> Result<Vec<u8>, String> {
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    wire(value.id(), payload.as_bytes())
}

#[test]
fn explicit_motion_framed_intent_drag_edit_and_terminal_custody() -> Result<(), String> {
    // Three finite delivery shapes: coalesced, a split inside a movement frame,
    // and byte fragments. This is the original simulated driver, not native auth.
    for delivery in 0..3 {
        let (mut c, t) = ready_custody_mode(true)?;
        assert!(c.diagnostics().loaded && c.diagnostics().batch_received);
        assert_eq!(t.borrow().play, 1);
        assert!(c.bootstrap().gameplay().pending_teleport().is_none());
        assert_eq!(c.bootstrap().gameplay().ground_tick(), 0);
        let mut burst = wire(0x2b, &[16])?; // Actual encoded Input jump intent.
        burst.extend(movement([8.1, 1.5, 8.0])?);
        burst.extend(movement([8.2, 1.5, 8.0])?);
        burst.extend(tick_frame()); // Client tick notification grants no time.
        match delivery {
            0 => send(&mut c, &t, burst)?,
            1 => {
                send(&mut c, &t, burst[..11].to_vec())?;
                send(&mut c, &t, burst[11..].to_vec())?;
            }
            _ => {
                for byte in burst {
                    send(&mut c, &t, vec![byte])?;
                }
            }
        }
        assert_eq!(c.bootstrap().gameplay().ground_tick(), 0);
        assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
        c.tick().map_err(show)?;
        for _ in 0..24 {
            c.poll().map_err(show)?;
        }
        let jumped = c
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("jump")?;
        assert_eq!(jumped.position, [8.2, 1.5, 8.0]);
        assert_eq!(jumped.vertical_velocity, 0.375);
        assert!(jumped.jump_held);
        assert_eq!(c.bootstrap().gameplay().ground_tick(), 1);

        send(&mut c, &t, custody_frame(0, 36, 0, 0, &[(36, 0)], 8)?)?;
        let state = c.bootstrap().gameplay().inventory_state();
        let mut drag = drag_frame(state, -999, 4, &[], 8)?;
        drag.extend(drag_frame(state, 38, 5, &[], 8)?);
        send(&mut c, &t, drag)?;
        assert!(!c.tick().map_err(show)?); // Silent physics must preserve gesture.
        assert_eq!(c.bootstrap().gameplay().queued_outputs(), 0);
        assert_eq!(c.bootstrap().gameplay().ground_tick(), 2);
        send(&mut c, &t, drag_frame(state, -999, 6, &[(38, 1)], 7)?)?;
        assert_eq!(c.bootstrap().gameplay().inventory_refusals(), 0);
        assert_eq!(total_items(&c)?, 8);
        assert_eq!(
            c.bootstrap().gameplay().host().cursor().map(|s| s.count()),
            Some(7)
        );

        let stamp = c
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("midair")?;
        send(&mut c, &t, movement([8.2, 7.0, 8.0])?)?;
        let pending = c
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .ok_or("correction")?;
        assert_eq!(pending.motion_stamp().ok_or("stamp")?.snapshot, stamp);
        assert_eq!(pending.motion_stamp().ok_or("stamp")?.tick, 2);
        assert!(c.tick().is_err());
        send(&mut c, &t, movement([8.3, 1.875, 8.0])?)?;
        send(&mut c, &t, wire(0x2b, &[0])?)?; // Retained input while exact ACK waits.
        let ack = ironleaf_java::teleport::encode_accept(
            ironleaf_java::teleport::TeleportAccept {
                id: pending.id(),
                position: pending.position(),
                yaw: 45.0,
                pitch: 0.0,
            },
            ironleaf_java::teleport::TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        send(&mut c, &t, wire(0, ack.as_bytes())?)?;
        assert!(c.observation().ready_for_actions);
        let acknowledged = c
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("ACK")?;
        assert_eq!(acknowledged.position, stamp.position);
        assert_eq!(acknowledged.vertical_velocity, stamp.vertical_velocity);
        assert!(acknowledged.jump_held && !acknowledged.controls.jump_requested);
        assert_eq!(c.bootstrap().gameplay().ground_tick(), 2);

        send(
            &mut c,
            &t,
            motion_codec_frame(ServerboundGameplay::SelectedSlot(2))?,
        )?;
        send(
            &mut c,
            &t,
            motion_codec_frame(ServerboundGameplay::UseItemOn(
                ironleaf_java::gameplay::UseItemOn {
                    hand: 0,
                    packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
                    face: 1,
                    relative_hit: [0.5; 3],
                    inside: false,
                    world_border_hit: false,
                    sequence: 1,
                },
            ))?,
        )?;
        assert_eq!(total_items(&c)?, 7);
        assert_eq!(revision(&c), 1);
        for (status, seq) in [(0, 2), (2, 0)] {
            send(&mut c, &t, action(status, seq)?)?;
        }
        assert_eq!(revision(&c), 1); // Cancel cannot publish a block edit.
        send(&mut c, &t, action(3, 3)?)?;
        assert_eq!(revision(&c), 1); // Finish alone cannot resurrect the attempt.
        send(&mut c, &t, action(0, 4)?)?;
        send(&mut c, &t, action(3, 5)?)?;
        assert_eq!(revision(&c), 2);
        send(&mut c, &t, wire(0x13, &[0])?)?;
        assert_eq!(total_items(&c)?, 7);
        let terminal = c.bootstrap().gameplay().host().motion_snapshot();
        let parts = c.close_into_session_parts().map_err(show)?;
        assert_eq!(parts.motion, terminal);
        assert_eq!(parts.cursor.cursor(), None);
        let custody = crate::session_custody::SessionCustody::from_motion_parts(parts, [7; 16]);
        let record = custody.record([4; 16]).map_err(show)?;
        let bytes = ironleaf_storage::playable::encode_playable_record(
            &record,
            crate::session_custody::LIMITS,
        )
        .map_err(show)?;
        let decoded = ironleaf_storage::playable::decode_playable_record(
            &bytes,
            crate::session_custody::LIMITS,
        )
        .map_err(show)?;
        assert_eq!(decoded, record);
        let restored =
            crate::session_custody::SessionCustody::from_record(&decoded, 1).map_err(show)?;
        assert_eq!(restored.motion_snapshot(), terminal);
        assert_eq!(restored.item_count(), 7);
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn explicit_motion_framed_output_failure_retains_midair_cursor_and_storage() -> Result<(), String> {
    let (mut c, t) = ready_custody_mode(true)?;
    let mut intent = wire(0x2b, &[16])?;
    intent.extend(movement([8.1, 1.5, 8.0])?);
    send(&mut c, &t, intent)?;
    c.tick().map_err(show)?;
    for _ in 0..24 {
        c.poll().map_err(show)?;
    }
    send(&mut c, &t, custody_frame(0, 36, 0, 0, &[(36, 0)], 8)?)?;
    let state = c.bootstrap().gameplay().inventory_state();
    send(&mut c, &t, drag_frame(state, -999, 4, &[], 8)?)?;
    send(&mut c, &t, drag_frame(state, 9, 5, &[], 8)?)?;
    let before = c.bootstrap().gameplay().host().motion_snapshot();
    t.borrow_mut().write_override = Some(0);
    send(&mut c, &t, drag_frame(state, -999, 6, &[(9, 1)], 7)?)?;
    assert_eq!(total_items(&c)?, 8);
    c.inner
        .core
        .transport
        .as_mut()
        .ok_or("transport")?
        .bad_write = true;
    let mut failed = false;
    for _ in 0..24 {
        if c.poll().is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed && c.is_closed());
    assert_eq!(c.bootstrap().gameplay().ground_tick(), 1);
    assert_eq!(c.bootstrap().gameplay().host().motion_snapshot(), before);
    let parts = c.into_session_parts().map_err(show)?;
    assert_eq!(parts.motion, before);
    assert_eq!(parts.cursor.cursor().map(|s| s.count()), Some(7));
    assert_eq!(parts.actor.inventory.slots()[9].map(|s| s.count()), Some(1));
    let custody = crate::session_custody::SessionCustody::from_motion_parts(parts, [7; 16]);
    assert_eq!(custody.item_count(), 8);
    assert_eq!(custody.motion_snapshot(), before);
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn explicit_motion_framed_malformed_packet_retains_cursor_and_pending_correction()
-> Result<(), String> {
    let (mut c, t) = ready_custody_mode(true)?;
    send(&mut c, &t, custody_frame(0, 36, 0, 0, &[(36, 0)], 8)?)?;
    send(&mut c, &t, movement([8.0, 7.0, 8.0])?)?;
    let pending = c.bootstrap().gameplay().pending_teleport();
    assert!(pending.is_some());
    let before = c.bootstrap().gameplay().host().motion_snapshot();
    // Complete one-byte body with an unterminated packet-ID VarInt. Splitting
    // the frame prefix from its body cannot publish any part of the packet.
    send(&mut c, &t, vec![1])?;
    assert!(!c.is_closed());
    t.borrow_mut().injected.push_back(vec![0x80]);
    let mut refused = false;
    for _ in 0..24 {
        if c.poll().is_err() {
            refused = true;
            break;
        }
    }
    assert!(refused && c.is_closed());
    assert_eq!(c.bootstrap().gameplay().pending_teleport(), pending);
    assert_eq!(c.bootstrap().gameplay().host().motion_snapshot(), before);
    assert_eq!(c.bootstrap().gameplay().ground_tick(), 0);
    let parts = c.into_session_parts().map_err(show)?;
    assert_eq!(parts.motion, before);
    assert_eq!(parts.cursor.cursor().map(|s| s.count()), Some(8));
    let custody = crate::session_custody::SessionCustody::from_motion_parts(parts, [7; 16]);
    assert_eq!(custody.item_count(), 8);
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn crafting_offhand_drag_swap_replay_close_and_terminal_custody_survive_every_split()
-> Result<(), String> {
    let mut frames = custody_frame(0, 36, 0, 0, &[(36, 0)], 8)?;
    frames.extend(custody_frame(0, -999, 0, 5, &[], 8)?);
    frames.extend(custody_frame(0, 1, 1, 5, &[], 8)?);
    frames.extend(custody_frame(0, 45, 1, 5, &[], 8)?);
    frames.extend(custody_frame(0, -999, 2, 5, &[(1, 4), (45, 4)], 0)?);
    frames.extend(custody_frame(0, 1, 1, 0, &[(1, 2)], 2)?);
    let swap = custody_frame(0, 1, 40, 2, &[(1, 4), (45, 2)], 2)?;
    frames.extend(swap.clone());
    frames.extend(custody_frame(0, 1, 40, 2, &[(1, 2), (45, 4)], 2)?);
    frames.extend(swap);
    frames.extend(wire(0x13, &[0])?);
    for split in 0..=frames.len() {
        let (mut c, trace) = ready_custody()?;
        if split != 0 {
            send(&mut c, &trace, frames[..split].to_vec())?;
        }
        if split != frames.len() {
            send(&mut c, &trace, frames[split..].to_vec())?;
        }
        for _ in 0..128 {
            c.poll().map_err(show)?;
        }
        let g = c.bootstrap().gameplay();
        assert_eq!(g.inventory_state(), 7, "split{split}");
        assert_eq!(g.inventory_refusals(), 1);
        assert_eq!(
            g.last_inventory_refusal(),
            Some(crate::gameplay_slice::InventoryRefusal::Replay)
        );
        assert_eq!(g.host().cursor(), None);
        assert_eq!(
            g.host().actor().map_err(show)?.inventory.slots()[0].map(|value| value.count()),
            Some(4)
        );
        assert_eq!(
            g.host().actor().map_err(show)?.inventory.slots()[40].map(|value| value.count()),
            Some(4)
        );
        assert!(
            g.host().actor().map_err(show)?.inventory.slots()[36..40]
                .iter()
                .all(Option::is_none)
        );
        assert_eq!(total_items(&c)?, 8);
        assert!(!c.is_closed());
        let FractionalSessionParts {
            editor: _editor,
            actor,
            cursor,
            motion,
            resources: _,
        } = c.close_into_session_parts().map_err(show)?;
        assert!(motion.is_none());
        assert_eq!(actor.inventory.slots().len(), 41);
        assert_eq!(
            actor.inventory.slots()[40].map(|value| value.count()),
            Some(4)
        );
        assert_eq!(cursor.cursor(), None);
        assert_eq!(trace.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn offhand_swap_failed_transport_output_retains_offhand_until_terminal_handback()
-> Result<(), String> {
    let (mut c, trace) = ready_custody()?;
    trace.borrow_mut().write_override = Some(0);
    send(
        &mut c,
        &trace,
        custody_frame(0, 36, 40, 2, &[(36, 0), (45, 8)], 0)?,
    )?;
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[40]
            .map(|value| value.count()),
        Some(8)
    );
    c.inner
        .core
        .transport
        .as_mut()
        .ok_or("transport")?
        .bad_write = true;
    let mut failed = false;
    for _ in 0..24 {
        if c.poll().is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed && c.is_closed());
    assert_eq!(total_items(&c)?, 8);
    let FractionalSessionParts {
        editor: _editor,
        actor,
        cursor,
        motion,
        resources: _,
    } = c.into_session_parts().map_err(show)?;
    assert!(motion.is_none());
    assert_eq!(actor.inventory.slots().len(), 41);
    assert_eq!(
        actor.inventory.slots()[40].map(|value| value.count()),
        Some(8)
    );
    assert!(actor.inventory.slots()[..40].iter().all(Option::is_none));
    assert_eq!(cursor.cursor(), None);
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}
fn predicted_transfer_frame(state: i32, slot: i16, pickup: bool) -> Result<Vec<u8>, String> {
    let mut body = vec![0];
    let (bytes, length) = ironleaf_wire::primitive::encode_varint(state);
    body.extend_from_slice(&bytes[..length]);
    body.extend_from_slice(&slot.to_be_bytes());
    body.extend([0, 0, 1]); // Left click, one exact changed slot.
    body.extend_from_slice(&slot.to_be_bytes());
    // The driver fixture maps its sole item to external ID1, component-free.
    if pickup {
        body.extend([0, 1, 1, 8, 0, 0]);
    } else {
        body.extend([1, 1, 8, 0, 0, 0]);
    }
    wire(0x12, &body)
}

fn drag_frame(
    state: i32,
    slot: i16,
    button: u8,
    changes: &[(i16, u8)],
    cursor: u8,
) -> Result<Vec<u8>, String> {
    let mut body = vec![0];
    let (encoded, length) = ironleaf_wire::primitive::encode_varint(state);
    body.extend_from_slice(&encoded[..length]);
    body.extend_from_slice(&slot.to_be_bytes());
    body.extend([button, 5, changes.len() as u8]);
    for (slot, count) in changes {
        body.extend_from_slice(&slot.to_be_bytes());
        body.extend([1, 1, *count, 0, 0]);
    }
    if cursor == 0 {
        body.push(0);
    } else {
        body.extend([1, 1, cursor, 0, 0]);
    }
    wire(0x12, &body)
}

fn quick_move_frame(
    state: i32,
    slot: i16,
    button: u8,
    destination: i16,
) -> Result<Vec<u8>, String> {
    let mut body = vec![0];
    let (encoded, length) = ironleaf_wire::primitive::encode_varint(state);
    body.extend_from_slice(&encoded[..length]);
    body.extend_from_slice(&slot.to_be_bytes());
    body.extend([button, 1, 2]); // Mode1, exact source and destination changes.
    body.extend_from_slice(&slot.to_be_bytes());
    body.push(0);
    body.extend_from_slice(&destination.to_be_bytes());
    body.extend([1, 1, 8, 0, 0, 0]); // Fixture item1/count8, no components/cursor.
    wire(0x12, &body)
}

#[test]
fn quick_move_roundtrip_close_and_replay_survive_every_coalesced_frame_split() -> Result<(), String>
{
    let first = quick_move_frame(0, 36, 0, 9)?;
    let mut frames = first.clone();
    frames.extend(quick_move_frame(0, 9, 1, 36)?);
    frames.extend(first); // Full-cycle stale semantic replay must be refused.
    frames.extend(wire(0x13, &[0])?);
    for split in 0..=frames.len() {
        let (mut c, t) = ready()?;
        if split != 0 {
            send(&mut c, &t, frames[..split].to_vec())?;
        }
        if split != frames.len() {
            send(&mut c, &t, frames[split..].to_vec())?;
        }
        for _ in 0..128 {
            c.poll().map_err(show)?;
        }
        let g = c.bootstrap().gameplay();
        assert_eq!(g.inventory_state(), 4, "split{split}");
        assert_eq!(g.inventory_refusals(), 1);
        assert_eq!(
            g.last_inventory_refusal(),
            Some(crate::gameplay_slice::InventoryRefusal::Replay)
        );
        assert_eq!(g.host().cursor(), None);
        assert_eq!(count(&c)?, 8);
        assert_eq!(total_items(&c)?, 8);
        assert!(!c.is_closed());
        let FractionalSessionParts {
            editor,
            actor,
            cursor,
            motion,
            resources: _,
        } = c.close_into_session_parts().map_err(show)?;
        assert!(motion.is_none());
        let custody =
            crate::session_custody::SessionCustody::from_parts(editor, actor, cursor, [7; 16]);
        assert_eq!(custody.item_count(), 8);
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn quick_move_then_selected_hotbar_placement_and_disconnect_record_preserve_counts()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, quick_move_frame(0, 36, 0, 9)?)?;
    send(&mut c, &t, quick_move_frame(1, 9, 1, 36)?)?;
    let selected = ServerboundGameplay::SelectedSlot(0);
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &selected,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    send(&mut c, &t, wire(selected.id(), payload.as_bytes())?)?;
    let place = ServerboundGameplay::UseItemOn(ironleaf_java::gameplay::UseItemOn {
        hand: 0,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence: 1,
    });
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &place,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    send(&mut c, &t, wire(place.id(), payload.as_bytes())?)?;
    assert_eq!(revision(&c), 1);
    assert_eq!(count(&c)?, 7);
    assert_eq!(total_items(&c)?, 7);
    // Disconnect with the post-placement stack carried, not silently returned.
    let state = c.bootstrap().gameplay().inventory_state();
    send(&mut c, &t, click_frame(state, 36, 0, 0)?)?;
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .cursor()
            .map(|value| value.count()),
        Some(7)
    );
    let FractionalSessionParts {
        editor,
        actor,
        cursor,
        motion,
        resources: _,
    } = c.close_into_session_parts().map_err(show)?;
    assert!(motion.is_none());
    let custody =
        crate::session_custody::SessionCustody::from_parts(editor, actor, cursor, [7; 16]);
    let record = custody.record([4; 16]).map_err(show)?;
    let bytes =
        ironleaf_storage::playable::encode_playable_record(&record, crate::session_custody::LIMITS)
            .map_err(show)?;
    let record =
        ironleaf_storage::playable::decode_playable_record(&bytes, crate::session_custody::LIMITS)
            .map_err(show)?;
    let restored = crate::session_custody::SessionCustody::from_record(&record, 1).map_err(show)?;
    assert_eq!(restored.item_count(), 7);
    assert_eq!(
        restored.cursor().cursor().map(|value| value.count()),
        Some(7)
    );
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn quick_move_failed_transport_output_keeps_committed_destination_for_retained_handback()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    t.borrow_mut().write_override = Some(0);
    send(&mut c, &t, quick_move_frame(0, 36, 0, 9)?)?;
    assert_eq!(c.bootstrap().gameplay().inventory_state(), 1);
    assert_eq!(total_items(&c)?, 8);
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[9]
            .map(|value| value.count()),
        Some(8)
    );
    c.inner
        .core
        .transport
        .as_mut()
        .ok_or("transport")?
        .bad_write = true;
    let mut failed = false;
    for _ in 0..24 {
        if c.poll().is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed && c.is_closed());
    let FractionalSessionParts {
        editor,
        actor,
        cursor,
        motion,
        resources: _,
    } = c.into_session_parts().map_err(show)?;
    assert!(motion.is_none());
    let custody =
        crate::session_custody::SessionCustody::from_parts(editor, actor, cursor, [7; 16]);
    assert_eq!(custody.item_count(), 8);
    assert_eq!(
        custody.actor().inventory.slots()[9].map(|value| value.count()),
        Some(8)
    );
    assert_eq!(custody.cursor().cursor(), None);
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn drag_start_add_end_and_close_survive_coalescing_and_every_byte_split() -> Result<(), String> {
    let mut frames = predicted_transfer_frame(0, 36, true)?;
    frames.extend(drag_frame(0, -999, 0, &[], 8)?);
    frames.extend(drag_frame(0, 9, 1, &[], 8)?);
    frames.extend(drag_frame(0, 10, 1, &[], 8)?);
    frames.extend(drag_frame(0, -999, 2, &[(9, 4), (10, 4)], 0)?);
    frames.extend(wire(0x13, &[0])?);
    for split in 0..=frames.len() {
        let (mut c, t) = ready()?;
        if split != 0 {
            send(&mut c, &t, frames[..split].to_vec())?;
        }
        if split != frames.len() {
            send(&mut c, &t, frames[split..].to_vec())?;
        }
        for _ in 0..128 {
            c.poll().map_err(show)?;
        }
        let g = c.bootstrap().gameplay();
        assert_eq!(g.inventory_state(), 3, "split{split}");
        assert_eq!(g.inventory_refusals(), 0);
        assert_eq!(g.host().cursor(), None);
        for slot in [9, 10] {
            assert_eq!(
                g.host().actor().map_err(show)?.inventory.slots()[slot].map(|value| value.count()),
                Some(4)
            );
        }
        assert_eq!(total_items(&c)?, 8);
        assert!(!c.is_closed());
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn right_drag_then_selected_hotbar_placement_uses_distributed_authoritative_count()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, predicted_transfer_frame(0, 36, true)?)?;
    let mut frames = drag_frame(1, -999, 4, &[], 8)?;
    frames.extend(drag_frame(1, 38, 5, &[], 8)?);
    frames.extend(drag_frame(1, 9, 5, &[], 8)?);
    frames.extend(drag_frame(1, -999, 6, &[(38, 1), (9, 1)], 6)?);
    send(&mut c, &t, frames)?;
    for _ in 0..64 {
        c.poll().map_err(show)?;
    }
    assert_eq!(total_items(&c)?, 8);
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .cursor()
            .map(|value| value.count()),
        Some(6)
    );
    let selected = ServerboundGameplay::SelectedSlot(2);
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &selected,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    send(&mut c, &t, wire(selected.id(), payload.as_bytes())?)?;
    let place = ServerboundGameplay::UseItemOn(ironleaf_java::gameplay::UseItemOn {
        hand: 0,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence: 1,
    });
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &place,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    send(&mut c, &t, wire(place.id(), payload.as_bytes())?)?;
    assert_eq!(revision(&c), 1);
    assert_eq!(total_items(&c)?, 7);
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[2],
        None
    );
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .cursor()
            .map(|value| value.count()),
        Some(6)
    );
    let FractionalSessionParts {
        editor,
        actor,
        cursor,
        motion,
        resources: _,
    } = c.close_into_session_parts().map_err(show)?;
    assert!(motion.is_none());
    let custody =
        crate::session_custody::SessionCustody::from_parts(editor, actor, cursor, [7; 16]);
    let record = custody.record([4; 16]).map_err(show)?;
    let bytes =
        ironleaf_storage::playable::encode_playable_record(&record, crate::session_custody::LIMITS)
            .map_err(show)?;
    let record =
        ironleaf_storage::playable::decode_playable_record(&bytes, crate::session_custody::LIMITS)
            .map_err(show)?;
    let restored = crate::session_custody::SessionCustody::from_record(&record, 1).map_err(show)?;
    assert_eq!(restored.item_count(), 7);
    assert_eq!(
        restored.cursor().cursor().map(|value| value.count()),
        Some(6)
    );
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn failed_drag_transport_output_retains_committed_cursor_and_storage_for_handback()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, predicted_transfer_frame(0, 36, true)?)?;
    send(&mut c, &t, drag_frame(1, -999, 4, &[], 8)?)?;
    send(&mut c, &t, drag_frame(1, 9, 5, &[], 8)?)?;
    t.borrow_mut().write_override = Some(0);
    send(&mut c, &t, drag_frame(1, -999, 6, &[(9, 1)], 7)?)?;
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .cursor()
            .map(|value| value.count()),
        Some(7)
    );
    assert_eq!(total_items(&c)?, 8);
    c.inner
        .core
        .transport
        .as_mut()
        .ok_or("transport")?
        .bad_write = true;
    let mut failed = false;
    for _ in 0..24 {
        if c.poll().is_err() {
            failed = true;
            break;
        }
    }
    assert!(failed && c.is_closed());
    assert_eq!(total_items(&c)?, 8);
    let FractionalSessionParts {
        editor,
        actor,
        cursor,
        motion,
        resources: _,
    } = c.into_session_parts().map_err(show)?;
    assert!(motion.is_none());
    let custody =
        crate::session_custody::SessionCustody::from_parts(editor, actor, cursor, [7; 16]);
    assert_eq!(custody.item_count(), 8);
    assert_eq!(
        custody.actor().inventory.slots()[9].map(|value| value.count()),
        Some(1)
    );
    assert_eq!(
        custody.cursor().cursor().map(|value| value.count()),
        Some(7)
    );
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn pipelined_pickup_place_interleaved_base_and_replay_survive_every_frame_split()
-> Result<(), String> {
    let pickup = predicted_transfer_frame(0, 36, true)?;
    let mut pipeline = pickup.clone();
    pipeline.extend(predicted_transfer_frame(0, 9, false)?);
    for split in 0..=pipeline.len() {
        let (mut c, t) = ready()?;
        if split != 0 {
            send(&mut c, &t, pipeline[..split].to_vec())?;
        }
        if split != pipeline.len() {
            send(&mut c, &t, pipeline[split..].to_vec())?;
        }
        let g = c.bootstrap().gameplay();
        assert_eq!(g.inventory_state(), 2, "split{split}");
        assert_eq!(g.inventory_refusals(), 0);
        assert_eq!(g.host().cursor(), None);
        assert_eq!(
            g.host().actor().map_err(show)?.inventory.slots()[9].map(|s| s.count()),
            Some(8)
        );
        assert_eq!(total_items(&c)?, 8);

        let mut interleaved = predicted_transfer_frame(1, 9, true)?;
        interleaved.extend(predicted_transfer_frame(1, 36, false)?);
        send(&mut c, &t, interleaved)?;
        assert_eq!(c.bootstrap().gameplay().inventory_state(), 4);
        assert_eq!(c.bootstrap().gameplay().inventory_refusals(), 0);
        let revision = c
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .revision;
        send(&mut c, &t, pickup.clone())?;
        let g = c.bootstrap().gameplay();
        assert_eq!(
            g.last_inventory_refusal(),
            Some(crate::gameplay_slice::InventoryRefusal::Replay)
        );
        assert_eq!(g.host().actor().map_err(show)?.revision, revision);
        assert_eq!(g.host().cursor(), None);
        assert_eq!(count(&c)?, 8);
        assert_eq!(total_items(&c)?, 8);
        assert!(!c.is_closed());
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
#[test]
fn storage_cursor_selected_placement_and_dig_sequence_survive_every_frame_split()
-> Result<(), String> {
    for split in 0..=10 {
        let (mut c, t) = ready()?;
        for (slot, button, mode) in [(36, 0, 0), (9, 1, 0), (9, 0, 0), (9, 2, 2)] {
            let frame = click_frame(
                c.bootstrap().gameplay().inventory_state(),
                slot,
                button,
                mode,
            )?;
            let at = split.min(frame.len());
            if at > 0 {
                send(&mut c, &t, frame[..at].to_vec())?;
            }
            if at < frame.len() {
                send(&mut c, &t, frame[at..].to_vec())?;
            }
            assert_eq!(total_items(&c)?, 8);
        }
        let selected = ServerboundGameplay::SelectedSlot(2);
        let payload = ironleaf_java::gameplay::encode_serverbound(
            &selected,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        send(&mut c, &t, wire(selected.id(), payload.as_bytes())?)?;
        send(&mut c, &t, movement([8.05, 1.0, 8.0])?)?;
        // Existing crouch/sprint notifications are exercised, but physics is
        // deliberately not claimed by this finite ground-editing acceptance test.
        send(&mut c, &t, wire(0x2b, &[0x20])?)?;
        send(&mut c, &t, wire(42, &[1, 1, 0])?)?;
        send(&mut c, &t, wire(42, &[1, 2, 0])?)?;
        let place = ServerboundGameplay::UseItemOn(ironleaf_java::gameplay::UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        });
        let payload = ironleaf_java::gameplay::encode_serverbound(
            &place,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        send(&mut c, &t, wire(place.id(), payload.as_bytes())?)?;
        assert_eq!(total_items(&c)?, 7);
        assert_eq!(revision(&c), 1);
        send(&mut c, &t, action(0, 2)?)?;
        let frame = click_frame(c.bootstrap().gameplay().inventory_state(), 38, 1, 0)?;
        send(&mut c, &t, frame)?;
        assert_eq!(
            c.bootstrap().gameplay().host().cursor().map(|s| s.count()),
            Some(4)
        );
        // Inventory actor revision invalidates the old dig attempt.
        send(&mut c, &t, action(3, 3)?)?;
        assert_eq!(revision(&c), 1);
        send(&mut c, &t, action(0, 4)?)?;
        send(&mut c, &t, action(2, 0)?)?;
        send(&mut c, &t, action(0, 5)?)?;
        send(&mut c, &t, action(3, 6)?)?;
        assert_eq!(revision(&c), 2);
        send(&mut c, &t, movement([8.05, 2.0, 8.0])?)?;
        let actor_revision = c
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .revision;
        let pending = c.bootstrap().gameplay().pending_teleport();
        assert!(pending.is_some());
        send(&mut c, &t, wire(0x13, &[0])?)?;
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .revision,
            actor_revision
        );
        assert_eq!(c.bootstrap().gameplay().pending_teleport(), pending);
        assert!(!c.observation().ready_for_actions);
        assert_eq!(total_items(&c)?, 7);
        let ack = correction_ack(&c, 0)?;
        send(&mut c, &t, ack)?;
        assert!(c.observation().ready_for_actions);
        c.tick().map_err(show)?;
        for _ in 0..24 {
            c.poll().map_err(show)?;
        }
        assert_eq!(c.bootstrap().gameplay().host().cursor(), None);
        assert_eq!(total_items(&c)?, 7);
        assert!(!c.is_closed());
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}
#[test]
fn failed_transport_output_keeps_committed_cursor_on_closed_connection() -> Result<(), String> {
    let (mut c, t) = ready()?;
    t.borrow_mut().write_override = Some(0);
    t.borrow_mut().injected.push_back(click_frame(0, 36, 0, 0)?);
    for _ in 0..8 {
        c.poll().map_err(show)?;
    }
    assert_eq!(
        c.bootstrap().gameplay().host().cursor().map(|s| s.count()),
        Some(8)
    );
    c.inner
        .core
        .transport
        .as_mut()
        .ok_or("transport")?
        .bad_write = true;
    let mut rejected = false;
    for _ in 0..24 {
        if c.poll().is_err() {
            rejected = true;
            break;
        }
    }
    assert!(rejected && c.is_closed());
    assert_eq!(total_items(&c)?, 8);
    assert_eq!(
        c.bootstrap().gameplay().host().cursor().map(|s| s.count()),
        Some(8)
    );
    assert_eq!(c.bootstrap().gameplay().inventory_state(), 1);
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn crouch_sprint_body_and_ack_use_the_same_server_tick_authority() -> Result<(), String> {
    let (mut c, t) = ready()?;
    send(&mut c, &t, wire(0x2b, &[32])?)?;
    assert!(c.bootstrap().gameplay().ground_controls().crouching);
    send(&mut c, &t, movement([8.1, 1.0, 8.0])?)?;
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.1, 1.0, 8.0]);
    let tick = c.bootstrap().gameplay().ground_tick();
    send(&mut c, &t, tick_frame())?;
    assert_eq!(c.bootstrap().gameplay().ground_tick(), tick);
    send(&mut c, &t, movement([8.15, 1.0, 8.0])?)?;
    assert!(c.bootstrap().gameplay().pending_teleport().is_some());
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.1, 1.0, 8.0]);
    // Matching ID alone cannot bypass body/speed with different ACK coordinates.
    let pending = c
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("pending")?;
    let malicious = ironleaf_java::teleport::encode_accept(
        ironleaf_java::teleport::TeleportAccept {
            id: pending.id(),
            position: [8.8, 1.0, 8.0],
            yaw: 0.0,
            pitch: 0.0,
        },
        ironleaf_java::teleport::TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    send(&mut c, &t, wire(0, malicious.as_bytes())?)?;
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.1, 1.0, 8.0]);
    assert_ne!(
        c.bootstrap()
            .gameplay()
            .pending_teleport()
            .ok_or("replacement")?
            .id(),
        pending.id()
    );
    let ack = correction_ack(&c, 0)?;
    send(&mut c, &t, ack)?;
    c.tick().map_err(show)?;
    for _ in 0..12 {
        c.poll().map_err(show)?;
    }
    send(&mut c, &t, wire(0x2b, &[0])?)?;
    send(&mut c, &t, movement([8.4, 1.0, 8.0])?)?;
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.4, 1.0, 8.0]);
    c.tick().map_err(show)?;
    for _ in 0..12 {
        c.poll().map_err(show)?;
    }
    send(&mut c, &t, wire(42, &[1, 1, 0])?)?;
    assert!(c.bootstrap().gameplay().ground_controls().sprinting);
    send(&mut c, &t, movement([8.8, 1.0, 8.0])?)?;
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.8, 1.0, 8.0]);
    // Target9 intersects the0.6-wide body, despite its center remaining in8.
    let place = ServerboundGameplay::UseItemOn(ironleaf_java::gameplay::UseItemOn {
        hand: 0,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence: 1,
    });
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &place,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    send(&mut c, &t, wire(place.id(), payload.as_bytes())?)?;
    assert_eq!(revision(&c), 0);
    assert_eq!(total_items(&c)?, 8);
    send(&mut c, &t, action(0, 2)?)?;
    send(&mut c, &t, action(3, 3)?)?;
    assert_eq!(revision(&c), 0); // Cannot remove a support block under the body.
    send(&mut c, &t, wire(42, &[1, 2, 0])?)?;
    assert!(!c.bootstrap().gameplay().ground_controls().sprinting);
    send(&mut c, &t, wire(0x2b, &[16])?)?;
    assert!(c.bootstrap().gameplay().ground_controls().jump_requested);
    send(&mut c, &t, movement([8.8, 1.4, 8.0])?)?;
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.8, 1.0, 8.0]);
    assert!(c.bootstrap().gameplay().pending_teleport().is_some());
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
