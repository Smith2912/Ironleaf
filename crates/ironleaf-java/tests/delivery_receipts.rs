//! Prospective scripts only; this worker has executed no fixture or callback.
use ironleaf_java::{delivery::*, delivery_scheduler::*, driver::*};
use ironleaf_wire::frame::FrameLimits;
use std::collections::VecDeque;
#[derive(Clone, Copy)]
enum Reply {
    All,
    Bytes(usize),
    Pending,
    Fault,
}
struct Script {
    replies: VecDeque<Reply>,
    offers: Vec<Vec<u8>>,
    reads: usize,
}
impl Script {
    fn new(replies: &[Reply]) -> Self {
        Self {
            replies: replies.iter().copied().collect(),
            offers: Vec::new(),
            reads: 0,
        }
    }
}
impl CandidateTransport for Script {
    fn read(&mut self, _: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.reads += 1;
        Err(TransportFault)
    }
    fn write(&mut self, bytes: &[u8]) -> Result<WriteResult, TransportFault> {
        self.offers.push(bytes.to_vec());
        match self.replies.pop_front().unwrap_or(Reply::Pending) {
            Reply::All => Ok(WriteResult::Bytes(bytes.len())),
            Reply::Bytes(n) => Ok(WriteResult::Bytes(n)),
            Reply::Pending => Ok(WriteResult::Pending),
            Reply::Fault => Err(TransportFault),
        }
    }
}
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn owner() -> Result<DeliveryOwner, String> {
    DeliveryOwner::new(DeliveryLimits {
        maximum_frames: 4,
        maximum_retained_bytes: 256,
        frame: FrameLimits {
            maximum_body_bytes: 64,
            maximum_length_prefix_bytes: 3,
        },
    })
    .map_err(show)
}
fn frame(owner: &mut DeliveryOwner) -> Result<DeliveryToken, String> {
    owner.push(vec![3, 0, 0xaa, 0xbb]).map_err(show)
}
fn budget() -> DeliverySweepBudget {
    DeliverySweepBudget {
        maximum_visits: 64,
        per_connection: WriteBudget {
            maximum_operations: 16,
            maximum_bytes: 65536,
        },
        aggregate: WriteBudget {
            maximum_operations: 1024,
            maximum_bytes: 4194304,
        },
    }
}

#[test]
fn generation_and_all_row_progress_do_not_infer_completion() -> Result<(), String> {
    let mut a = owner()?;
    let b = owner()?;
    let generation = a.generation();
    let first = frame(&mut a)?;
    let second = frame(&mut a)?;
    assert!(first.belongs_to(generation));
    assert!(!first.belongs_to(b.generation()));
    assert_eq!(b.progress(first), Err(DeliveryError::ForeignToken));
    assert_eq!(
        a.progress(second),
        Ok(DeliveryProgress::Queued { total_bytes: 4 })
    );
    assert_eq!(a.acknowledge(second, 1), Err(DeliveryError::NotFront));
    a.acknowledge(first, 1).map_err(show)?;
    assert_eq!(
        a.progress(first),
        Ok(DeliveryProgress::PartiallyWritten {
            written: 1,
            total_bytes: 4
        })
    );
    let receipt = a
        .acknowledge(first, 3)
        .map_err(show)?
        .ok_or("missing completion")?;
    assert_eq!(receipt.token, first);
    assert_eq!(a.progress(first), Err(DeliveryError::StaleToken));
    assert_eq!(a.generation(), generation);
    a.cancel();
    assert_eq!(a.progress(second), Err(DeliveryError::StaleToken));
    assert!(second.belongs_to(generation));
    Ok(())
}

#[test]
fn receipt_capacity_preflight_applies_even_without_write_credit() -> Result<(), String> {
    let mut a = owner()?;
    frame(&mut a)?;
    frame(&mut a)?;
    let mut script = Script::new(&[Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None];
    let mut receipts = [None];
    let mut zero = budget();
    zero.aggregate.maximum_operations = 0;
    {
        let mut slots = [DeliverySlot {
            owner: &mut a,
            transport: &mut script,
        }];
        assert_eq!(
            scheduler.sweep_with_receipts(&mut slots, zero, &mut events, &mut receipts),
            Err(DeliverySweepError::ReceiptCapacity)
        );
    }
    assert_eq!(a.len(), 2);
    assert_eq!(scheduler.cursor(), 0);
    assert!(script.offers.is_empty());
    assert_eq!(events, [None]);
    assert_eq!(receipts, [None]);
    let mut adequate = [None; 2];
    let report = scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut a,
                transport: &mut script,
            }],
            zero,
            &mut events,
            &mut adequate,
        )
        .map_err(show)?;
    assert_eq!(report.completed_frames, 0);
    assert_eq!(report.sweep.slots_visited, 0);
    Ok(())
}

#[test]
fn partial_then_whole_hands_off_once_and_preserves_receipt_tail() -> Result<(), String> {
    let mut a = owner()?;
    let token = frame(&mut a)?;
    let retained = a.retained_bytes();
    let mut script = Script::new(&[Reply::Bytes(1), Reply::Pending, Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None];
    let mut receipts = [None; 2];
    let first = scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut a,
                transport: &mut script,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(first.completed_frames, 0);
    assert_eq!(a.retained_bytes(), retained);
    assert_eq!(receipts, [None; 2]);
    let second = scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut a,
                transport: &mut script,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(second.completed_frames, 1);
    let completion = receipts[0].ok_or("missing receipt")?;
    assert_eq!(completion.slot, 0);
    assert_eq!(completion.receipt.token, token);
    assert_eq!(completion.receipt.total_bytes, 4);
    assert_eq!(completion.receipt.released_capacity, retained);
    assert_eq!(receipts[1], None);
    let third = scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut a,
                transport: &mut script,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(third.completed_frames, 0);
    assert_eq!(receipts[0], Some(completion));
    assert_eq!(
        script.offers,
        vec![
            vec![3, 0, 0xaa, 0xbb],
            vec![0, 0xaa, 0xbb],
            vec![0, 0xaa, 0xbb]
        ]
    );
    assert_eq!(script.reads, 0);
    Ok(())
}

#[test]
fn completion_survives_later_fault_without_cleanup_becoming_completion() -> Result<(), String> {
    let mut a = owner()?;
    let first = frame(&mut a)?;
    let second = frame(&mut a)?;
    let mut script = Script::new(&[Reply::All, Reply::Bytes(1), Reply::Fault]);
    let mut events = [None];
    let mut receipts = [None; 2];
    let report = DeliveryScheduler::new()
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut a,
                transport: &mut script,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(report.completed_frames, 1);
    assert_eq!(report.sweep.written, 5);
    assert_eq!(receipts[0].ok_or("missing receipt")?.receipt.token, first);
    assert_eq!(receipts[1], None);
    let event = events[0].ok_or("missing event")?;
    assert_eq!(event.fault, Some(DeliveryWriteFault::Transport));
    let cleanup = event.cleanup.ok_or("missing cleanup")?;
    assert_eq!(cleanup.frames, 1);
    assert_eq!(cleanup.original_bytes, 4);
    assert_eq!(cleanup.remaining_bytes, 3);
    assert_eq!(a.progress(second), Err(DeliveryError::StaleToken));
    assert!(a.is_closed());
    Ok(())
}

#[test]
fn receipt_preflight_uses_cursor_selected_owners_not_unvisited_owners() -> Result<(), String> {
    let mut a = owner()?;
    let mut b = owner()?;
    let token = frame(&mut b)?;
    let mut sa = Script::new(&[]);
    let mut sb = Script::new(&[Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None];
    let mut one = budget();
    one.maximum_visits = 1;
    {
        let mut slots = [
            DeliverySlot {
                owner: &mut a,
                transport: &mut sa,
            },
            DeliverySlot {
                owner: &mut b,
                transport: &mut sb,
            },
        ];
        assert_eq!(
            scheduler
                .sweep_with_receipts(&mut slots, one, &mut events, &mut [])
                .map_err(show)?
                .completed_frames,
            0
        );
    }
    assert_eq!(scheduler.cursor(), 1);
    {
        let mut slots = [
            DeliverySlot {
                owner: &mut a,
                transport: &mut sa,
            },
            DeliverySlot {
                owner: &mut b,
                transport: &mut sb,
            },
        ];
        assert_eq!(
            scheduler.sweep_with_receipts(&mut slots, one, &mut events, &mut []),
            Err(DeliverySweepError::ReceiptCapacity)
        );
    }
    assert_eq!(scheduler.cursor(), 1);
    assert!(sb.offers.is_empty());
    let mut receipts = [None];
    let report = scheduler
        .sweep_with_receipts(
            &mut [
                DeliverySlot {
                    owner: &mut a,
                    transport: &mut sa,
                },
                DeliverySlot {
                    owner: &mut b,
                    transport: &mut sb,
                },
            ],
            one,
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(report.completed_frames, 1);
    assert_eq!(receipts[0].ok_or("missing receipt")?.slot, 1);
    assert_eq!(receipts[0].ok_or("missing receipt")?.receipt.token, token);
    Ok(())
}

#[test]
fn multiple_owner_receipts_follow_visit_then_fifo_order() -> Result<(), String> {
    let mut a = owner()?;
    let mut b = owner()?;
    let a0 = frame(&mut a)?;
    let a1 = frame(&mut a)?;
    let b0 = frame(&mut b)?;
    let mut sa = Script::new(&[Reply::All, Reply::All]);
    let mut sb = Script::new(&[Reply::All]);
    let mut events = [None; 3];
    let mut receipts = [None; 4];
    let report = DeliveryScheduler::new()
        .sweep_with_receipts(
            &mut [
                DeliverySlot {
                    owner: &mut a,
                    transport: &mut sa,
                },
                DeliverySlot {
                    owner: &mut b,
                    transport: &mut sb,
                },
            ],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(report.completed_frames, 3);
    for (index, (slot, token)) in [(0, a0), (0, a1), (1, b0)].into_iter().enumerate() {
        let actual = receipts[index].ok_or("missing receipt")?;
        assert_eq!((actual.slot, actual.receipt.token), (slot, token));
    }
    assert_eq!(receipts[3], None);
    assert_eq!(events[2], None);
    assert_eq!((a.retained_bytes(), b.retained_bytes()), (0, 0));
    Ok(())
}

#[test]
fn cancelled_and_invalid_writes_never_issue_completion() -> Result<(), String> {
    for reply in [Reply::Bytes(0), Reply::Bytes(5), Reply::Fault] {
        let mut a = owner()?;
        frame(&mut a)?;
        let mut script = Script::new(&[reply]);
        let mut events = [None];
        let mut receipts = [None];
        let report = DeliveryScheduler::new()
            .sweep_with_receipts(
                &mut [DeliverySlot {
                    owner: &mut a,
                    transport: &mut script,
                }],
                budget(),
                &mut events,
                &mut receipts,
            )
            .map_err(show)?;
        assert_eq!(report.completed_frames, 0);
        assert_eq!(receipts, [None]);
        assert!(a.is_closed());
        assert_eq!(
            events[0]
                .ok_or("missing event")?
                .cleanup
                .ok_or("missing cleanup")?
                .frames,
            1
        );
    }
    let mut a = owner()?;
    frame(&mut a)?;
    a.cancel();
    let mut script = Script::new(&[Reply::All]);
    let mut events = [None];
    let report = DeliveryScheduler::new()
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut a,
                transport: &mut script,
            }],
            budget(),
            &mut events,
            &mut [],
        )
        .map_err(show)?;
    assert_eq!(report.completed_frames, 0);
    assert!(script.offers.is_empty());
    Ok(())
}

#[test]
fn legacy_sweep_discards_completions_and_zero_visits_need_no_receipt_cells() -> Result<(), String> {
    let mut a = owner()?;
    let token = frame(&mut a)?;
    let mut script = Script::new(&[Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut zero = budget();
    zero.maximum_visits = 0;
    assert_eq!(
        scheduler
            .sweep_with_receipts(
                &mut [DeliverySlot {
                    owner: &mut a,
                    transport: &mut script
                }],
                zero,
                &mut [],
                &mut []
            )
            .map_err(show)?
            .completed_frames,
        0
    );
    assert_eq!(
        a.progress(token),
        Ok(DeliveryProgress::Queued { total_bytes: 4 })
    );
    let mut events = [None];
    assert_eq!(
        scheduler
            .sweep(
                &mut [DeliverySlot {
                    owner: &mut a,
                    transport: &mut script
                }],
                budget(),
                &mut events
            )
            .map_err(show)?
            .written,
        4
    );
    assert_eq!(a.progress(token), Err(DeliveryError::StaleToken));
    assert_eq!(script.reads, 0);
    Ok(())
}
