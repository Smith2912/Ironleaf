//! Scripted bookkeeping only; no production receipt, seal, or native session.
use super::*;

fn cursor() -> SegmentCursor {
    SegmentCursor {
        frames: vec![vec![1, 2, 3], vec![4, 5]],
        frame: 0,
        offset: 0,
        offered: 0,
        total: 5,
        fault: false,
    }
}

#[test]
fn partial_writes_preserve_exact_frame_and_offset() -> Result<(), String> {
    let mut state = cursor();
    assert_eq!(state.offer(2), Some(&[1, 2][..]));
    state.pending();
    assert_eq!((state.frame, state.offset), (0, 0));
    assert_eq!(state.offer(3), Some(&[1, 2, 3][..]));
    state.written(2).map_err(|e| format!("{e:?}"))?;
    assert_eq!((state.frame, state.offset), (0, 2));
    assert_eq!(state.remaining(), Some(&[3][..]));
    assert_eq!(state.offer(1), Some(&[3][..]));
    state.written(1).map_err(|e| format!("{e:?}"))?;
    assert_eq!((state.frame, state.offset), (1, 0));
    assert!(!state.complete());
    assert_eq!(state.offer(2), Some(&[4, 5][..]));
    state.written(2).map_err(|e| format!("{e:?}"))?;
    assert!(state.complete());
    Ok(())
}

#[test]
fn unknown_or_impossible_write_is_sticky_and_preserves_last_offset() -> Result<(), String> {
    let mut state = cursor();
    assert_eq!(state.offer(3), Some(&[1, 2, 3][..]));
    state.written(1).map_err(|e| format!("{e:?}"))?;
    state.unknown();
    assert_eq!((state.frame, state.offset), (0, 1));
    assert_eq!(state.remaining(), None);
    assert_eq!(state.written(1), Err(TransferError::UnknownOutput));
    assert!(!state.complete());
    let mut invalid = cursor();
    assert_eq!(invalid.offer(1), Some(&[1][..]));
    assert_eq!(invalid.written(2), Err(TransferError::InvalidCount));
    assert_eq!((invalid.frame, invalid.offset), (0, 0));
    assert!(invalid.fault);
    assert_eq!(invalid.frames, vec![vec![1, 2, 3], vec![4, 5]]);
    Ok(())
}

#[test]
fn handoff_refusal_preserves_owner_and_success_is_one_shot() {
    let mut slot = Some(vec![1, 2, 3]);
    let original = slot.as_ref().map(|value| value.as_ptr());
    assert_eq!(
        handoff(&mut slot, |_owner| Err("stale")),
        Err(ReceiptHandoffError::Refused("stale"))
    );
    assert_eq!(slot.as_deref(), Some(&[1, 2, 3][..]));
    assert_eq!(slot.as_ref().map(|value| value.as_ptr()), original);
    let result: Result<(), ReceiptHandoffError<()>> = handoff(&mut slot, |_owner| Ok(()));
    assert_eq!(result, Ok(()));
    assert_eq!(
        handoff(&mut slot, |_owner| Ok::<(), ()>(())),
        Err(ReceiptHandoffError::AlreadyConsumed)
    );
}

#[test]
fn checked_close_retains_transport_on_refusal_and_drops_only_on_success() {
    use std::{cell::Cell, rc::Rc};
    struct Owned(Rc<Cell<usize>>);
    impl Drop for Owned {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let dropped = Rc::new(Cell::new(0));
    let mut slot = Some(Owned(Rc::clone(&dropped)));
    let before = slot.as_ref().map(|owner| owner as *const Owned);
    let refused = close_transport(&mut slot, |_owner| Err::<(), _>("shutdown failed"));
    assert!(matches!(
        refused,
        Err(SharedCloseError::Shutdown("shutdown failed"))
    ));
    assert_eq!(slot.as_ref().map(|owner| owner as *const Owned), before);
    assert_eq!(dropped.get(), 0);
    let closed = close_transport(&mut slot, |_owner| Ok::<_, ()>(7));
    assert!(matches!(closed, Ok(7)));
    assert!(slot.is_none());
    assert_eq!(dropped.get(), 1);
    assert!(matches!(
        close_transport(&mut slot, |_owner| Ok::<_, ()>(7)),
        Err(SharedCloseError::MissingTransport)
    ));
}

// Actual-core fixture cases for ROOT: expire before begin_play and assert the
// native hook is not called; expire during before_action and assert the ready
// bytes remain inaccessible to poll/packet/consume; EOF and malformed frames
// retain buffered bytes, set the sticky fault, and cause no later native read.
// A final successful write crossing its deadline retains its exact count and
// cannot begin Play after the deadline. These require the real V2/core fixture.
