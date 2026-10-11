//! Prospective ownership assertions only; no helper or scenario executed.
use ironleaf_java::delivery::*;
use ironleaf_wire::{WireError, frame::FrameLimits};
fn limits() -> DeliveryLimits {
    DeliveryLimits {
        maximum_frames: 3,
        maximum_retained_bytes: 1024,
        frame: FrameLimits {
            maximum_body_bytes: 32,
            maximum_length_prefix_bytes: 3,
        },
    }
}
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn frame() -> Vec<u8> {
    vec![1, 0]
}
fn padded() -> Vec<u8> {
    let mut v = Vec::with_capacity(64);
    v.extend_from_slice(&[1, 0]);
    v
}
#[test]
fn independent_policy_bounds_refuse_before_any_owner_admission() {
    for bad in [
        DeliveryLimits {
            maximum_frames: 0,
            ..limits()
        },
        DeliveryLimits {
            maximum_frames: 17,
            ..limits()
        },
        DeliveryLimits {
            maximum_retained_bytes: 0,
            ..limits()
        },
        DeliveryLimits {
            maximum_retained_bytes: 65537,
            ..limits()
        },
        DeliveryLimits {
            frame: FrameLimits {
                maximum_body_bytes: 0,
                ..limits().frame
            },
            ..limits()
        },
        DeliveryLimits {
            frame: FrameLimits {
                maximum_body_bytes: 1025,
                ..limits().frame
            },
            ..limits()
        },
        DeliveryLimits {
            frame: FrameLimits {
                maximum_length_prefix_bytes: 0,
                ..limits().frame
            },
            ..limits()
        },
        DeliveryLimits {
            frame: FrameLimits {
                maximum_length_prefix_bytes: 6,
                ..limits().frame
            },
            ..limits()
        },
    ] {
        assert_eq!(
            DeliveryOwner::new(bad).err(),
            Some(DeliveryError::InvalidLimits)
        );
    }
}
#[test]
fn opaque_unknown_id_frame_is_owned_without_copy_and_full_queue_returns_allocation()
-> Result<(), String> {
    let mut owner = DeliveryOwner::new(DeliveryLimits {
        maximum_frames: 1,
        ..limits()
    })
    .map_err(show)?;
    let raw = vec![1, 127];
    let ptr = raw.as_ptr();
    let cap = raw.capacity();
    let token = owner.push(raw).map_err(show)?;
    let front = owner.front().ok_or("front")?;
    assert_eq!(front.remaining, &[1, 127]);
    assert_eq!(front.remaining.as_ptr(), ptr);
    assert_eq!(front.token, token);
    assert_eq!(owner.retained_bytes(), cap);
    let raw = frame();
    let ptr = raw.as_ptr();
    let cap = raw.capacity();
    let len = raw.len();
    let failed = match owner.push(raw) {
        Err(e) => e,
        Ok(_) => return Err("admitted full".into()),
    };
    assert_eq!(failed.error, DeliveryError::FrameLimit);
    assert_eq!(
        (
            failed.frame.as_ptr(),
            failed.frame.len(),
            failed.frame.capacity()
        ),
        (ptr, len, cap)
    );
    assert_eq!(owner.len(), 1);
    Ok(())
}
#[test]
fn retained_capacity_not_remaining_length_controls_exact_admission() -> Result<(), String> {
    let first = padded();
    let capacity = first.capacity();
    let mut owner = DeliveryOwner::new(DeliveryLimits {
        maximum_retained_bytes: capacity,
        ..limits()
    })
    .map_err(show)?;
    let token = owner.push(first).map_err(show)?;
    assert_eq!(owner.acknowledge(token, 1).map_err(show)?, None);
    assert_eq!(owner.front().ok_or("front")?.remaining, &[0]);
    assert_eq!(owner.retained_bytes(), capacity);
    let next = frame();
    let ptr = next.as_ptr();
    let cap = next.capacity();
    let error = match owner.push(next) {
        Err(e) => e,
        Ok(_) => return Err("capacity refunded early".into()),
    };
    assert_eq!(error.error, DeliveryError::RetainedLimit);
    assert_eq!((error.frame.as_ptr(), error.frame.capacity()), (ptr, cap));
    let receipt = owner
        .acknowledge(token, 1)
        .map_err(show)?
        .ok_or("receipt")?;
    assert_eq!(
        (receipt.total_bytes, receipt.released_capacity),
        (2, capacity)
    );
    assert_eq!(owner.retained_bytes(), 0);
    owner.push(error.frame).map_err(show)?;
    Ok(())
}
#[test]
fn zero_partial_and_whole_ack_preserve_offsets_then_release_capacity() -> Result<(), String> {
    let mut owner = DeliveryOwner::new(limits()).map_err(show)?;
    let raw = padded();
    let cap = raw.capacity();
    let token = owner.push(raw).map_err(show)?;
    assert_eq!(owner.acknowledge(token, 0).map_err(show)?, None);
    assert_eq!(owner.front().ok_or("front")?.offset, 0);
    assert_eq!(owner.acknowledge(token, 1).map_err(show)?, None);
    assert_eq!(owner.front().ok_or("front")?.offset, 1);
    assert_eq!(owner.retained_bytes(), cap);
    let receipt = owner
        .acknowledge(token, 1)
        .map_err(show)?
        .ok_or("receipt")?;
    assert_eq!(
        receipt,
        DeliveryReceipt {
            token,
            total_bytes: 2,
            released_capacity: cap
        }
    );
    assert!(owner.front().is_none());
    assert_eq!(owner.len(), 0);
    assert_eq!(
        owner.acknowledge(token, 0).err(),
        Some(DeliveryError::StaleToken)
    );
    let next = owner.push(frame()).map_err(show)?;
    assert_ne!(next, token);
    Ok(())
}
#[test]
fn foreign_nonfront_stale_and_over_acknowledgements_leave_owner_unchanged() -> Result<(), String> {
    let mut owner = DeliveryOwner::new(limits()).map_err(show)?;
    let first = owner.push(frame()).map_err(show)?;
    let second = owner.push(frame()).map_err(show)?;
    let retained = owner.retained_bytes();
    let mut other = DeliveryOwner::new(limits()).map_err(show)?;
    let foreign = other.push(frame()).map_err(show)?;
    assert_eq!(
        owner.acknowledge(foreign, 1).err(),
        Some(DeliveryError::ForeignToken)
    );
    assert_eq!(
        owner.acknowledge(second, 0).err(),
        Some(DeliveryError::NotFront)
    );
    assert_eq!(
        owner.acknowledge(first, 3).err(),
        Some(DeliveryError::OverAcknowledgement)
    );
    assert_eq!(
        (
            owner.len(),
            owner.retained_bytes(),
            owner.front().ok_or("front")?.offset
        ),
        (2, retained, 0)
    );
    owner.acknowledge(first, 2).map_err(show)?;
    assert_eq!(
        owner.acknowledge(first, 1).err(),
        Some(DeliveryError::StaleToken)
    );
    assert_eq!(owner.front().ok_or("front")?.token, second);
    Ok(())
}
#[test]
fn incomplete_coalesced_empty_and_negative_id_frames_return_original_bytes() -> Result<(), String> {
    let mut owner = DeliveryOwner::new(limits()).map_err(show)?;
    for (raw, expected) in [
        (vec![], DeliveryError::IncompleteFrame),
        (vec![1], DeliveryError::IncompleteFrame),
        (vec![1, 0, 1, 0], DeliveryError::TrailingFrame),
        (vec![0], DeliveryError::Malformed(WireError::EmptyFrame)),
        (
            vec![1, 0x80],
            DeliveryError::Malformed(WireError::TruncatedPacketId),
        ),
        (
            vec![5, 0xff, 0xff, 0xff, 0xff, 0x0f],
            DeliveryError::Malformed(WireError::InvalidPacketId),
        ),
    ] {
        let ptr = raw.as_ptr();
        let cap = raw.capacity();
        let original = raw.clone();
        let failed = match owner.push(raw) {
            Err(e) => e,
            Ok(_) => return Err("bad admission".into()),
        };
        assert_eq!(failed.error, expected);
        assert_eq!(failed.frame, original);
        assert_eq!((failed.frame.as_ptr(), failed.frame.capacity()), (ptr, cap));
        assert_eq!((owner.len(), owner.retained_bytes()), (0, 0));
    }
    Ok(())
}
#[test]
fn current_frame_and_capacity_caps_reject_before_malformed_prefix_parse() -> Result<(), String> {
    let mut owner = DeliveryOwner::new(DeliveryLimits {
        frame: FrameLimits {
            maximum_body_bytes: 2,
            maximum_length_prefix_bytes: 3,
        },
        ..limits()
    })
    .map_err(show)?;
    let raw = vec![0xff; 6];
    let ptr = raw.as_ptr();
    let failed = match owner.push(raw) {
        Err(e) => e,
        Ok(_) => return Err("bad admission".into()),
    };
    assert_eq!(failed.error, DeliveryError::FrameLimit);
    assert_eq!(failed.frame.as_ptr(), ptr);
    let raw = padded();
    let cap = raw.capacity();
    let mut owner = DeliveryOwner::new(DeliveryLimits {
        maximum_retained_bytes: cap - 1,
        ..limits()
    })
    .map_err(show)?;
    let failed = match owner.push(raw) {
        Err(e) => e,
        Ok(_) => return Err("capacity admission".into()),
    };
    assert_eq!(failed.error, DeliveryError::RetainedLimit);
    assert_eq!(owner.retained_bytes(), 0);
    Ok(())
}
#[test]
fn cancel_and_abort_are_terminal_accounted_discards_without_resume() -> Result<(), String> {
    for abort in [false, true] {
        let mut owner = DeliveryOwner::new(limits()).map_err(show)?;
        let first = padded();
        let cap = first.capacity();
        let first = owner.push(first).map_err(show)?;
        let second = frame();
        let total = cap + second.capacity();
        owner.push(second).map_err(show)?;
        owner.acknowledge(first, 1).map_err(show)?;
        let receipt = if abort { owner.abort() } else { owner.cancel() };
        assert_eq!(
            receipt,
            DiscardReceipt {
                frames: 2,
                original_bytes: 4,
                remaining_bytes: 3,
                released_capacity: total
            }
        );
        assert_eq!(
            (owner.len(), owner.retained_bytes(), owner.is_closed()),
            (0, 0, true)
        );
        assert!(owner.front().is_none());
        assert_eq!(
            owner.acknowledge(first, 1).err(),
            Some(DeliveryError::StaleToken)
        );
        assert_eq!(
            owner.abort(),
            DiscardReceipt {
                frames: 0,
                original_bytes: 0,
                remaining_bytes: 0,
                released_capacity: 0
            }
        );
        let raw = frame();
        let ptr = raw.as_ptr();
        let failed = match owner.push(raw) {
            Err(e) => e,
            Ok(_) => return Err("reopened".into()),
        };
        assert_eq!(failed.error, DeliveryError::Closed);
        assert_eq!(failed.frame.as_ptr(), ptr);
    }
    Ok(())
}
