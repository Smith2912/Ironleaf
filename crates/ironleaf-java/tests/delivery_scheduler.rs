//! Prospective source-only scripts: no callbacks, helpers or assertions executed.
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
fn queued() -> Result<DeliveryOwner, String> {
    let mut value = owner()?;
    value.push(vec![3, 0, 0xaa, 0xbb]).map_err(show)?;
    Ok(value)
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
fn event(
    events: &[Option<DeliveryWriteEvent>],
    index: usize,
) -> Result<DeliveryWriteEvent, String> {
    events
        .get(index)
        .copied()
        .flatten()
        .ok_or_else(|| "missing event".into())
}

#[test]
fn whole_preflight_and_zero_budgets_preserve_owner_cursor_and_callbacks() -> Result<(), String> {
    let mut scheduler = DeliveryScheduler::new();
    let mut owner = queued()?;
    let mut transport = Script::new(&[Reply::All]);
    let mut slots = [DeliverySlot {
        owner: &mut owner,
        transport: &mut transport,
    }];
    let mut events = [None; 1];
    assert_eq!(
        scheduler.sweep(&mut slots, budget(), &mut []).err(),
        Some(DeliverySweepError::EventCapacity)
    );
    for invalid in [
        DeliverySweepBudget {
            maximum_visits: 65,
            ..budget()
        },
        DeliverySweepBudget {
            per_connection: WriteBudget {
                maximum_operations: 17,
                maximum_bytes: 1,
            },
            ..budget()
        },
        DeliverySweepBudget {
            aggregate: WriteBudget {
                maximum_operations: 1025,
                maximum_bytes: 1,
            },
            ..budget()
        },
        DeliverySweepBudget {
            per_connection: WriteBudget {
                maximum_operations: 1,
                maximum_bytes: 65537,
            },
            ..budget()
        },
        DeliverySweepBudget {
            aggregate: WriteBudget {
                maximum_operations: 1,
                maximum_bytes: 4194305,
            },
            ..budget()
        },
    ] {
        assert_eq!(
            scheduler.sweep(&mut slots, invalid, &mut events).err(),
            Some(DeliverySweepError::InvalidBudget)
        );
    }
    for zero in [
        DeliverySweepBudget {
            maximum_visits: 0,
            ..budget()
        },
        DeliverySweepBudget {
            aggregate: WriteBudget {
                maximum_operations: 0,
                maximum_bytes: 1,
            },
            ..budget()
        },
        DeliverySweepBudget {
            aggregate: WriteBudget {
                maximum_operations: 1,
                maximum_bytes: 0,
            },
            ..budget()
        },
        DeliverySweepBudget {
            per_connection: WriteBudget {
                maximum_operations: 0,
                maximum_bytes: 1,
            },
            ..budget()
        },
        DeliverySweepBudget {
            per_connection: WriteBudget {
                maximum_operations: 1,
                maximum_bytes: 0,
            },
            ..budget()
        },
    ] {
        let r = scheduler
            .sweep(&mut slots, zero, &mut events)
            .map_err(show)?;
        assert_eq!((r.slots_visited, r.operations, r.written), (0, 0, 0));
    }
    assert_eq!(scheduler.cursor(), 0);
    assert_eq!(events, [None]);
    assert_eq!(owner.front().ok_or("front")?.offset, 0);
    assert!(transport.offers.is_empty());
    assert_eq!(transport.reads, 0);
    Ok(())
}

#[test]
fn slot_hard_limit_refuses_all_callbacks_and_exact_empty_slice_is_safe() -> Result<(), String> {
    let mut owners = (0..65).map(|_| queued()).collect::<Result<Vec<_>, _>>()?;
    let mut transports = (0..65)
        .map(|_| Script::new(&[Reply::All]))
        .collect::<Vec<_>>();
    let mut slots = owners
        .iter_mut()
        .zip(&mut transports)
        .map(|(owner, transport)| DeliverySlot { owner, transport })
        .collect::<Vec<_>>();
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 64];
    assert_eq!(
        scheduler.sweep(&mut slots, budget(), &mut events).err(),
        Some(DeliverySweepError::SlotLimit)
    );
    let r = scheduler
        .sweep::<Script>(&mut [], budget(), &mut events)
        .map_err(show)?;
    assert_eq!(r.slots_visited, 0);
    assert_eq!(scheduler.cursor(), 0);
    assert_eq!(events, [None; 64]);
    assert!(
        owners
            .iter()
            .all(|o| o.front().is_some_and(|f| f.offset == 0))
    );
    assert!(
        transports
            .iter()
            .all(|t| t.offers.is_empty() && t.reads == 0)
    );
    Ok(())
}

#[test]
fn aggregate_byte_credit_is_shared_and_front_offers_are_clamped() -> Result<(), String> {
    let mut a = queued()?;
    let mut b = queued()?;
    let mut ta = Script::new(&[Reply::All]);
    let mut tb = Script::new(&[Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 3];
    let work = DeliverySweepBudget {
        maximum_visits: 2,
        per_connection: WriteBudget {
            maximum_operations: 1,
            maximum_bytes: 2,
        },
        aggregate: WriteBudget {
            maximum_operations: 2,
            maximum_bytes: 3,
        },
    };
    let r = scheduler
        .sweep(
            &mut [
                DeliverySlot {
                    owner: &mut a,
                    transport: &mut ta,
                },
                DeliverySlot {
                    owner: &mut b,
                    transport: &mut tb,
                },
            ],
            work,
            &mut events,
        )
        .map_err(show)?;
    assert_eq!((r.slots_visited, r.operations, r.written), (2, 2, 3));
    assert_eq!(
        (event(&events, 0)?.written, event(&events, 1)?.written),
        (2, 1)
    );
    assert_eq!(events[2], None);
    assert_eq!(ta.offers, [vec![3, 0]]);
    assert_eq!(tb.offers, [vec![3]]);
    assert_eq!(a.front().ok_or("a")?.offset, 2);
    assert_eq!(b.front().ok_or("b")?.offset, 1);
    assert_eq!((ta.reads, tb.reads), (0, 0));
    Ok(())
}

#[test]
fn scarce_operations_resume_next_unvisited_and_full_cycles_rotate() -> Result<(), String> {
    let mut owners = (0..3).map(|_| queued()).collect::<Result<Vec<_>, _>>()?;
    let mut transports = (0..3)
        .map(|_| Script::new(&[Reply::Pending; 4]))
        .collect::<Vec<_>>();
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 3];
    let scarce = DeliverySweepBudget {
        aggregate: WriteBudget {
            maximum_operations: 1,
            maximum_bytes: 100,
        },
        ..budget()
    };
    for expected in 0..3 {
        let mut slots = owners
            .iter_mut()
            .zip(&mut transports)
            .map(|(owner, transport)| DeliverySlot { owner, transport })
            .collect::<Vec<_>>();
        let r = scheduler
            .sweep(&mut slots, scarce, &mut events)
            .map_err(show)?;
        assert_eq!((r.slots_visited, r.operations, r.written), (1, 1, 0));
        assert_eq!(event(&events, 0)?.slot, expected);
        assert_eq!(event(&events, 0)?.stop, DeliveryWriteStop::Pending);
        assert_eq!(scheduler.cursor(), (expected + 1) % 3);
    }
    for start in [0, 1] {
        let mut slots = owners
            .iter_mut()
            .zip(&mut transports)
            .map(|(owner, transport)| DeliverySlot { owner, transport })
            .collect::<Vec<_>>();
        let r = scheduler
            .sweep(&mut slots, budget(), &mut events)
            .map_err(show)?;
        assert_eq!(r.slots_visited, 3);
        assert_eq!(event(&events, 0)?.slot, start);
        assert_eq!(scheduler.cursor(), (start + 1) % 3);
    }
    assert!(
        transports
            .iter()
            .all(|t| t.offers.len() == 3 && t.reads == 0)
    );
    // Whole-cycle exhaustion must rotate too: repeated local16/global17 would
    // otherwise give the same owner sixteen operations and the other only one.
    let mut a = owner()?;
    let mut b = owner()?;
    let mut frame = vec![0; 64];
    frame[0] = 63;
    a.push(frame.clone()).map_err(show)?;
    b.push(frame).map_err(show)?;
    let mut ta = Script::new(&[Reply::Bytes(1); 32]);
    let mut tb = Script::new(&[Reply::Bytes(1); 32]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 2];
    let work = DeliverySweepBudget {
        aggregate: WriteBudget {
            maximum_operations: 17,
            maximum_bytes: 100,
        },
        ..budget()
    };
    for start in [0, 1] {
        let r = scheduler
            .sweep(
                &mut [
                    DeliverySlot {
                        owner: &mut a,
                        transport: &mut ta,
                    },
                    DeliverySlot {
                        owner: &mut b,
                        transport: &mut tb,
                    },
                ],
                work,
                &mut events,
            )
            .map_err(show)?;
        assert_eq!((r.slots_visited, r.operations, r.written), (2, 17, 17));
        assert_eq!(
            (
                event(&events, 0)?.slot,
                event(&events, 0)?.operations,
                event(&events, 1)?.operations
            ),
            (start, 16, 1)
        );
        assert_eq!(scheduler.cursor(), (start + 1) % 2);
    }
    assert_eq!(
        (a.front().ok_or("a")?.offset, b.front().ok_or("b")?.offset),
        (17, 17)
    );
    assert_eq!(
        (ta.offers.len(), tb.offers.len(), ta.reads, tb.reads),
        (17, 17, 0, 0)
    );
    Ok(())
}

#[test]
fn partial_acknowledgements_cross_frames_without_duplicate_bytes_or_credit_release()
-> Result<(), String> {
    let mut owner = queued()?;
    let retained = owner.retained_bytes();
    owner.push(vec![1, 0]).map_err(show)?;
    let mut transport = Script::new(&[Reply::Bytes(3), Reply::All, Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 1];
    let r = scheduler
        .sweep(
            &mut [DeliverySlot {
                owner: &mut owner,
                transport: &mut transport,
            }],
            budget(),
            &mut events,
        )
        .map_err(show)?;
    assert!(retained >= 4);
    assert_eq!((r.operations, r.written), (3, 6));
    assert_eq!(event(&events, 0)?.stop, DeliveryWriteStop::Drained);
    assert_eq!(
        transport.offers,
        [vec![3, 0, 0xaa, 0xbb], vec![0xbb], vec![1, 0]]
    );
    assert_eq!(owner.retained_bytes(), 0);
    assert!(owner.is_empty());
    assert!(!owner.is_closed());
    assert_eq!(transport.reads, 0);
    Ok(())
}

#[test]
fn pending_spends_one_operation_and_next_sweep_resumes_same_remaining_span() -> Result<(), String> {
    let mut owner = queued()?;
    let retained = owner.retained_bytes();
    let mut transport = Script::new(&[Reply::Bytes(1), Reply::Pending, Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 1];
    let r = scheduler
        .sweep(
            &mut [DeliverySlot {
                owner: &mut owner,
                transport: &mut transport,
            }],
            budget(),
            &mut events,
        )
        .map_err(show)?;
    assert_eq!((r.operations, r.written), (2, 1));
    assert_eq!(event(&events, 0)?.stop, DeliveryWriteStop::Pending);
    assert_eq!(owner.retained_bytes(), retained);
    assert_eq!(owner.front().ok_or("front")?.offset, 1);
    let r = scheduler
        .sweep(
            &mut [DeliverySlot {
                owner: &mut owner,
                transport: &mut transport,
            }],
            budget(),
            &mut events,
        )
        .map_err(show)?;
    assert_eq!((r.operations, r.written), (1, 3));
    assert_eq!(
        transport.offers,
        [
            vec![3, 0, 0xaa, 0xbb],
            vec![0, 0xaa, 0xbb],
            vec![0, 0xaa, 0xbb]
        ]
    );
    assert!(owner.is_empty());
    assert_eq!(transport.reads, 0);
    Ok(())
}

#[test]
fn faults_abort_exact_owner_preserve_prior_ack_and_allow_other_slot_progress() -> Result<(), String>
{
    for (reply, why) in [
        (Reply::Fault, DeliveryWriteFault::Transport),
        (Reply::Bytes(0), DeliveryWriteFault::WriteZero),
        (Reply::Bytes(4), DeliveryWriteFault::InvalidCount),
    ] {
        let mut a = queued()?;
        let retained = a.retained_bytes();
        let mut b = queued()?;
        let mut ta = Script::new(&[Reply::Bytes(1), reply]);
        let mut tb = Script::new(&[Reply::All]);
        let mut scheduler = DeliveryScheduler::new();
        let mut events = [None; 2];
        let r = scheduler
            .sweep(
                &mut [
                    DeliverySlot {
                        owner: &mut a,
                        transport: &mut ta,
                    },
                    DeliverySlot {
                        owner: &mut b,
                        transport: &mut tb,
                    },
                ],
                budget(),
                &mut events,
            )
            .map_err(show)?;
        assert_eq!((r.operations, r.written), (3, 5));
        let e = event(&events, 0)?;
        assert_eq!(e.fault, Some(why));
        assert_eq!(e.stop, DeliveryWriteStop::TransportFault);
        assert_eq!(
            e.cleanup,
            Some(DiscardReceipt {
                frames: 1,
                original_bytes: 4,
                remaining_bytes: 3,
                released_capacity: retained
            })
        );
        assert!(a.is_closed());
        assert!(a.is_empty());
        assert!(b.is_empty());
        assert!(!b.is_closed());
        assert_eq!(event(&events, 1)?.stop, DeliveryWriteStop::Drained);
        assert_eq!((ta.reads, tb.reads), (0, 0));
    }
    Ok(())
}

#[test]
fn empty_and_terminal_owners_are_visited_without_reads_or_writes() -> Result<(), String> {
    let mut empty = owner()?;
    let mut terminal = queued()?;
    terminal.cancel();
    let mut te = Script::new(&[]);
    let mut tt = Script::new(&[]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 2];
    let r = scheduler
        .sweep(
            &mut [
                DeliverySlot {
                    owner: &mut empty,
                    transport: &mut te,
                },
                DeliverySlot {
                    owner: &mut terminal,
                    transport: &mut tt,
                },
            ],
            budget(),
            &mut events,
        )
        .map_err(show)?;
    assert_eq!((r.slots_visited, r.operations, r.written), (2, 0, 0));
    assert_eq!(event(&events, 0)?.stop, DeliveryWriteStop::Empty);
    assert_eq!(event(&events, 1)?.stop, DeliveryWriteStop::Closed);
    assert_eq!(scheduler.cursor(), 1);
    assert!(te.offers.is_empty());
    assert!(tt.offers.is_empty());
    assert_eq!((te.reads, tt.reads), (0, 0));
    Ok(())
}
