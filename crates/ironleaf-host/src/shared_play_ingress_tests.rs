//! Structural scripted input tests only; no concrete authenticated session.
use super::*;
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
#[test]
fn actual_codecs_route_movement_dig_place_selection_and_ack_without_mutation() -> Result<(), String>
{
    use gameplay::{Movement, PlayerAction, UseItemOn};
    let packets = [
        ServerboundGameplay::Move(Movement {
            position: Some([0.5, 1.0, 0.5]),
            rotation: Some([2.0, 3.0]),
            flags: 1,
        }),
        ServerboundGameplay::Action(PlayerAction {
            action: 0,
            packed_position: 0,
            face: 1,
            sequence: 3,
        }),
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 0,
            packed_position: 0,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 4,
        }),
        ServerboundGameplay::SelectedSlot(3),
    ];
    for packet in packets {
        let payload = gameplay::encode_serverbound(
            &packet,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        let decoded = decode_shared_play(packet.id(), payload.as_bytes(), 3).map_err(show)?;
        match (packet, decoded) {
            (ServerboundGameplay::Move(left), SharedPlayInput::Move(right)) => {
                assert_eq!(left, right)
            }
            (ServerboundGameplay::Action(left), SharedPlayInput::Action(right)) => {
                assert_eq!(left, right)
            }
            (ServerboundGameplay::UseItemOn(left), SharedPlayInput::Place(right)) => {
                assert_eq!(left, right)
            }
            (ServerboundGameplay::SelectedSlot(left), SharedPlayInput::SelectedSlot(right)) => {
                assert_eq!(left, right)
            }
            _ => return Err("wrong route".into()),
        }
    }
    let value = teleport::TeleportAccept {
        id: 1,
        position: [0.5, 1.0, 0.5],
        yaw: 2.0,
        pitch: 3.0,
    };
    let payload = teleport::encode_accept(
        value,
        teleport::TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert!(
        matches!(decode_shared_play(0, payload.as_bytes(), 3).map_err(show)?, SharedPlayInput::Accept(actual) if actual == value)
    );
    Ok(())
}
#[test]
fn loading_controls_remain_distinct_and_malformed_input_does_not_become_action()
-> Result<(), String> {
    assert!(
        matches!(decode_shared_play(0x0b, &1.0f32.to_be_bytes(), 3).map_err(show)?, SharedPlayInput::BatchReceived(rate) if rate == 1.0)
    );
    assert!(matches!(
        decode_shared_play(0x2c, &[], 3).map_err(show)?,
        SharedPlayInput::Loaded
    ));
    for payload in [
        &[][..],
        &f32::NAN.to_be_bytes()[..],
        &0.0f32.to_be_bytes()[..],
        &65.0f32.to_be_bytes()[..],
    ] {
        assert!(decode_shared_play(0x0b, payload, 3).is_err());
    }
    assert!(SharedGroupClock::new(std::time::Duration::ZERO).is_err());
    assert!(decode_shared_play(0x2c, &[0], 3).is_err());
    assert!(decode_shared_play(0x2b, &[128], 3).is_err());
    assert!(decode_shared_play(0x1f, &[], 3).is_err());
    assert!(matches!(
        decode_shared_play(999, &[], 3),
        Err(SharedIngressError::UnknownPacket(999))
    ));
    // A well-formed sprint command must address the actual owner-derived entity.
    assert!(decode_shared_play(0x2a, &[4, 1, 0], 3).is_err());
    assert!(matches!(
        decode_shared_play(0x2a, &[3, 1, 0], 3).map_err(show)?,
        SharedPlayInput::Control(play_controls::AdvisoryControl::Sprint { active: true })
    ));
    Ok(())
}

fn stamp(tick: u64, position: [f64; 3]) -> ironleaf_integration::teleport_pending::MotionStamp {
    ironleaf_integration::teleport_pending::MotionStamp {
        tick,
        snapshot: ironleaf_sim::player_motion::MotionSnapshot {
            position,
            vertical_velocity: 0.0,
            grounded: true,
            jump_held: false,
            jump_delay: 0,
            controls: ironleaf_sim::ground_locomotion::GroundControls::default(),
        },
    }
}
fn report(
    actual: ironleaf_integration::teleport_pending::MotionStamp,
) -> ironleaf_sim::player_motion::MotionChangeReport {
    ironleaf_sim::player_motion::MotionChangeReport {
        snapshot: actual.snapshot,
        tick: actual.tick,
        jumped: false,
        blocked_axes: [false; 3],
        queries: 0,
    }
}
#[test]
fn original_ingress_queue_failure_and_prep_retry_preserve_reports_look_and_controls()
-> Result<(), String> {
    let original = stamp(9, [0.5, 1.0, 0.5]);
    let mut ingress = SharedMotionIngress::new(original, [1.0, 2.0]).map_err(show)?;
    for step in 1..=16 {
        let x = 0.5 + f64::from(step) * 0.1;
        ingress
            .queue_movement(gameplay::Movement {
                position: Some([x, 1.0, 0.5]),
                rotation: None,
                flags: 1,
            })
            .map_err(show)?;
    }
    let first = ingress.pending_input();
    assert!((first.horizontal[0] - 0.1).abs() < 1e-7);
    assert!(matches!(
        ingress.queue_movement(gameplay::Movement {
            position: Some([2.2, 1.0, 0.5]),
            rotation: Some([90.0, 20.0]),
            flags: 1,
        }),
        Err(SharedIngressError::QueueFull)
    ));
    assert_eq!(ingress.look(), [1.0, 2.0]);
    assert_eq!(ingress.pending_input(), first);
    // A preview is read-only. The original recent-height window accepts a
    // delayed height without adopting it or forcing a correction each tick.
    let mut predicted = stamp(10, [0.6, 1.42, 0.5]);
    predicted.snapshot.grounded = false;
    predicted.snapshot.vertical_velocity = 0.42;
    assert_eq!(ingress.correction_look(report(predicted)), None);
    assert_eq!(ingress.pending_input(), first);
    assert!(ingress.remember_committed(original, false).is_err());
    assert_eq!(ingress.pending_input(), first);
    ingress.remember_committed(predicted, false).map_err(show)?;
    let mut controls = predicted;
    controls.snapshot.controls.crouching = true;
    ingress.observe_controls(controls).map_err(show)?;
    // Already queued positions retain the original standing controls even
    // though the latest same-tick owner control was crouched afterwards.
    assert_eq!(ingress.pending_input().controls, first.controls);
    assert!(
        ingress
            .observe_controls(stamp(11, [0.6, 1.42, 0.5]))
            .is_err()
    );
    Ok(())
}
#[test]
fn oversized_horizontal_and_unknown_height_request_real_correction_without_position_adoption()
-> Result<(), String> {
    let original = stamp(9, [0.5, 1.0, 0.5]);
    let mut ingress = SharedMotionIngress::new(original, [10.0, 20.0]).map_err(show)?;
    ingress
        .queue_movement(gameplay::Movement {
            position: Some([40.0, 999.0, 0.5]),
            rotation: None,
            flags: 1,
        })
        .map_err(show)?;
    assert_eq!(ingress.pending_input().horizontal, [0.0; 2]);
    let actual = stamp(10, original.snapshot.position);
    assert_eq!(ingress.correction_look(report(actual)), Some([10.0, 20.0]));
    assert_eq!(ingress.ingress.stamp(), original);
    ingress.remember_committed(actual, true).map_err(show)?;
    assert_eq!(ingress.pending_input(), Default::default());
    assert_eq!(
        ingress.ingress.stamp().snapshot.position,
        original.snapshot.position
    );
    Ok(())
}
