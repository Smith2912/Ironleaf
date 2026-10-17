//! Prospective correlation assertions only: never execute scripts or helpers.
use ironleaf_java::{
    configuration_nested::NestedLimits, correlation::*, delivery::*, delivery_scheduler::*,
    driver::*, play::*, play_frame::*,
};
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::frame::FrameLimits;
use std::collections::VecDeque;
fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn delivery() -> Result<DeliveryOwner, String> {
    DeliveryOwner::new(DeliveryLimits {
        maximum_frames: 16,
        maximum_retained_bytes: 65536,
        frame: FrameLimits {
            maximum_body_bytes: 1024,
            maximum_length_prefix_bytes: 3,
        },
    })
    .map_err(show)
}
fn limits() -> PlayLimits {
    PlayLimits {
        nested: NestedLimits {
            maximum_payload_bytes: 1024,
            maximum_entries: 64,
            maximum_text_bytes: 1024,
            maximum_nbt_bytes: 1024,
            maximum_nbt_nodes: 64,
            maximum_work_units: 131072,
            nbt: NbtLimits {
                maximum_bytes: 1024,
                maximum_depth: 8,
                maximum_tags: 64,
                maximum_collection_length: 64,
                maximum_string_bytes: 512,
            },
        },
        maximum_sections_bytes: 1024,
        maximum_light_array_bytes: 2048,
    }
}
fn correction(id: i32) -> PositionCorrection {
    PositionCorrection {
        teleport_id: id,
        position_bits: [0x7ff8000000000123, 0x8000000000000000, 0x7ff0000000000000],
        delta_bits: [1, 2, 3],
        rotation_bits: [0x7fc01234, 0x80000000],
        flags: u32::MAX,
    }
}
fn accepted(id: i32) -> ServerboundPlay {
    ServerboundPlay::AcceptPosition(AcceptedPosition {
        teleport_id: id,
        position_bits: [u64::MAX; 3],
        rotation_bits: [u32::MAX; 2],
    })
}
fn whole(owner: &mut DeliveryOwner) -> Result<DeliveryReceipt, String> {
    let front = owner.front().ok_or("front")?;
    let token = front.token;
    let n = front.remaining.len();
    owner
        .acknowledge(token, n)
        .map_err(show)?
        .ok_or_else(|| "completion".into())
}
fn view(owner: &CorrelationOwner, kind: CorrelationKind) -> Result<CorrelationView, String> {
    owner.view(kind).ok_or_else(|| "record".into())
}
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
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        self.offers.push(source.to_vec());
        match self.replies.pop_front().unwrap_or(Reply::Pending) {
            Reply::All => Ok(WriteResult::Bytes(source.len())),
            Reply::Bytes(n) => Ok(WriteResult::Bytes(n)),
            Reply::Pending => Ok(WriteResult::Pending),
            Reply::Fault => Err(TransportFault),
        }
    }
}
fn budget() -> DeliverySweepBudget {
    DeliverySweepBudget {
        maximum_visits: 1,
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
fn construction_and_unsolicited_response_have_no_identity_or_delivery_effect() -> Result<(), String>
{
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    assert_eq!(correlation.generation(), owner.generation());
    assert_eq!(correlation.clock(), None);
    assert!(!correlation.is_closed());
    assert_eq!(correlation.view(CorrelationKind::KeepAlive), None);
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(0), 0)
            .err(),
        Some(CorrelationError::NoRequest)
    );
    assert_eq!(correlation.clock(), None);
    assert!(owner.is_empty());
    assert_eq!(
        CorrelationOwner::new(&mut owner).err(),
        Some(CorrelationError::AlreadyBound)
    );
    let mut burned = delivery()?;
    {
        let history = CorrelationOwner::new(&mut burned).map_err(show)?;
        assert_eq!(history.generation(), burned.generation());
    }
    assert_eq!(
        CorrelationOwner::new(&mut burned).err(),
        Some(CorrelationError::AlreadyBound)
    );
    assert!(burned.is_empty());
    assert!(!burned.is_closed());
    owner.abort();
    assert_eq!(
        CorrelationOwner::new(&mut owner).err(),
        Some(CorrelationError::Closed)
    );
    Ok(())
}

#[test]
fn literal_keepalive_partial_missing_evidence_whole_and_duplicate_are_distinct()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    let token = correlation
        .queue_keepalive(&mut owner, i64::MIN, 0, 10, limits())
        .map_err(show)?;
    assert_eq!(
        owner.front().ok_or("front")?.remaining,
        &[9, 0x2d, 0x80, 0, 0, 0, 0, 0, 0, 0]
    );
    owner.acknowledge(token, 1).map_err(show)?;
    correlation.sync(&owner, 1).map_err(show)?;
    assert_eq!(
        view(&correlation, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::PartiallyWritten { written: 1 }
    );
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(i64::MIN), 2)
            .err(),
        Some(CorrelationError::Undelivered)
    );
    assert_eq!(correlation.clock(), Some(1));
    let receipt = whole(&mut owner)?;
    let before = view(&correlation, CorrelationKind::KeepAlive)?;
    assert_eq!(
        correlation.sync(&owner, 3).err(),
        Some(CorrelationError::MissingEvidence)
    );
    assert_eq!(view(&correlation, CorrelationKind::KeepAlive)?, before);
    assert_eq!(correlation.clock(), Some(1));
    assert_eq!(
        correlation
            .completion(&owner, receipt, 3)
            .map_err(show)?
            .status,
        CorrelationStatus::FullyWritten
    );
    assert_eq!(
        correlation.completion(&owner, receipt, 4).err(),
        Some(CorrelationError::DuplicateCompletion)
    );
    assert_eq!(correlation.clock(), Some(3));
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(i64::MIN), 4)
            .map_err(show)?
            .status,
        CorrelationStatus::Accepted
    );
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(i64::MIN), 5)
            .err(),
        Some(CorrelationError::AlreadyAccepted)
    );
    assert_eq!(correlation.clock(), Some(4));
    Ok(())
}

#[test]
fn exact_receipt_metadata_and_removed_token_conjunction_rejects_fabrication() -> Result<(), String>
{
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    let token = correlation
        .queue_keepalive(&mut owner, 1, 0, 10, limits())
        .map_err(show)?;
    let cap = owner.retained_bytes();
    let apparent = DeliveryReceipt {
        token,
        total_bytes: 10,
        released_capacity: cap,
    };
    assert_eq!(
        correlation.completion(&owner, apparent, 1).err(),
        Some(CorrelationError::ReceiptPending)
    );
    owner.acknowledge(token, 1).map_err(show)?;
    assert_eq!(
        correlation.completion(&owner, apparent, 1).err(),
        Some(CorrelationError::ReceiptPending)
    );
    let receipt = whole(&mut owner)?;
    for wrong in [
        DeliveryReceipt {
            total_bytes: 9,
            ..receipt
        },
        DeliveryReceipt {
            released_capacity: receipt.released_capacity + 1,
            ..receipt
        },
    ] {
        assert_eq!(
            correlation.completion(&owner, wrong, 1).err(),
            Some(CorrelationError::ReceiptMismatch)
        );
    }
    let other = owner.push(vec![1, 0]).map_err(show)?;
    let other_receipt = whole(&mut owner)?;
    assert_eq!(other_receipt.token, other);
    assert_eq!(
        correlation.completion(&owner, other_receipt, 1).err(),
        Some(CorrelationError::UnknownReceipt)
    );
    let mut foreign = delivery()?;
    foreign.push(vec![1, 0]).map_err(show)?;
    let foreign_receipt = whole(&mut foreign)?;
    assert_eq!(
        correlation.completion(&owner, foreign_receipt, 1).err(),
        Some(CorrelationError::WrongGeneration)
    );
    assert_eq!(correlation.clock(), Some(0));
    correlation.completion(&owner, receipt, 1).map_err(show)?;
    Ok(())
}

#[test]
fn independent_kinds_preserve_raw_teleport_bits_without_applying_response_coordinates()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    correlation
        .queue_keepalive(&mut owner, i64::MIN, 0, 20, limits())
        .map_err(show)?;
    let raw = correction(i32::MIN);
    correlation
        .queue_teleport(&mut owner, raw, 0, 20, limits())
        .map_err(show)?;
    let first = whole(&mut owner)?;
    correlation.completion(&owner, first, 1).map_err(show)?;
    correlation
        .accept_serverbound(&owner, ServerboundPlay::KeepAlive(i64::MIN), 2)
        .map_err(show)?;
    let front = owner.front().ok_or("teleport")?;
    let decoded =
        decode_candidate_clientbound_play_frame(front.remaining, owner.limits().frame, limits())
            .map_err(show)?
            .ok_or("frame")?;
    assert!(matches!(decoded.payload, ClientboundPlay::Position(value) if value == raw));
    let second = whole(&mut owner)?;
    correlation.completion(&owner, second, 3).map_err(show)?;
    assert_eq!(
        correlation
            .accept_serverbound(&owner, accepted(i32::MIN), 4)
            .map_err(show)?
            .status,
        CorrelationStatus::Accepted
    );
    assert_eq!(
        view(&correlation, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::Accepted
    );
    assert_eq!(owner.len(), 0);
    Ok(())
}

#[test]
fn strict_signed_highwater_prevents_same_generation_reuse_and_cancel_keeps_bytes()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    correlation
        .queue_keepalive(&mut owner, i64::MIN, 0, 10, limits())
        .map_err(show)?;
    let retained = owner.retained_bytes();
    assert_eq!(
        correlation
            .queue_keepalive(&mut owner, i64::MIN + 1, 1, 10, limits())
            .err(),
        Some(CorrelationError::Occupied)
    );
    assert_eq!(correlation.clock(), Some(0));
    correlation
        .cancel(CorrelationKind::KeepAlive, 1)
        .map_err(show)?;
    assert_eq!((owner.len(), owner.retained_bytes()), (1, retained));
    assert_eq!(
        correlation
            .queue_keepalive(&mut owner, i64::MIN, 2, 10, limits())
            .err(),
        Some(CorrelationError::IdNotIncreasing)
    );
    correlation
        .queue_keepalive(&mut owner, i64::MIN + 1, 2, 10, limits())
        .map_err(show)?;
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(i64::MIN), 3)
            .err(),
        Some(CorrelationError::WrongId)
    );
    correlation
        .queue_teleport(&mut owner, correction(i32::MAX), 2, 1, limits())
        .map_err(show)?;
    correlation.expire(3).map_err(show)?;
    assert_eq!(
        correlation
            .queue_teleport(&mut owner, correction(i32::MAX), 3, 1, limits())
            .err(),
        Some(CorrelationError::IdNotIncreasing)
    );
    assert_eq!(
        correlation
            .queue_teleport(&mut owner, correction(i32::MIN), 3, 1, limits())
            .err(),
        Some(CorrelationError::IdNotIncreasing)
    );
    assert_eq!(correlation.clock(), Some(3));
    Ok(())
}

#[test]
fn caller_clock_timeout_overflow_and_exact_deadline_refusals_are_transactional()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    assert_eq!(
        correlation
            .queue_keepalive(&mut owner, 1, 0, 0, limits())
            .err(),
        Some(CorrelationError::InvalidTimeout)
    );
    assert_eq!(
        correlation
            .queue_keepalive(&mut owner, 1, u64::MAX, 1, limits())
            .err(),
        Some(CorrelationError::DeadlineOverflow)
    );
    assert_eq!(correlation.clock(), None);
    assert!(owner.is_empty());
    correlation
        .queue_keepalive(&mut owner, 1, 5, 5, limits())
        .map_err(show)?;
    let receipt = whole(&mut owner)?;
    let before = view(&correlation, CorrelationKind::KeepAlive)?;
    assert_eq!(
        correlation.completion(&owner, receipt, 10).err(),
        Some(CorrelationError::Expired)
    );
    assert_eq!(view(&correlation, CorrelationKind::KeepAlive)?, before);
    assert_eq!(correlation.clock(), Some(5));
    correlation.expire(10).map_err(show)?;
    assert_eq!(
        view(&correlation, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::Expired
    );
    assert_eq!(
        correlation
            .queue_keepalive(&mut owner, 2, 9, 1, limits())
            .err(),
        Some(CorrelationError::ClockRegression)
    );
    assert_eq!(
        correlation.cancel(CorrelationKind::KeepAlive, 9).err(),
        Some(CorrelationError::ClockRegression)
    );
    assert_eq!(correlation.clock(), Some(10));
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(1), 10)
            .err(),
        Some(CorrelationError::Expired)
    );
    Ok(())
}

#[test]
fn last_before_deadline_accepts_but_exact_deadline_requires_explicit_expire() -> Result<(), String>
{
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    correlation
        .queue_keepalive(&mut owner, 1, 0, 10, limits())
        .map_err(show)?;
    correlation
        .queue_teleport(&mut owner, correction(1), 0, 10, limits())
        .map_err(show)?;
    let first = whole(&mut owner)?;
    correlation.completion(&owner, first, 9).map_err(show)?;
    correlation
        .accept_serverbound(&owner, ServerboundPlay::KeepAlive(1), 9)
        .map_err(show)?;
    let receipt = whole(&mut owner)?;
    correlation.completion(&owner, receipt, 9).map_err(show)?;
    assert_eq!(
        correlation
            .accept_serverbound(&owner, accepted(1), 10)
            .err(),
        Some(CorrelationError::Expired)
    );
    assert_eq!(
        view(&correlation, CorrelationKind::Teleport)?.status,
        CorrelationStatus::FullyWritten
    );
    assert_eq!(correlation.clock(), Some(9));
    correlation.expire(10).map_err(show)?;
    assert_eq!(
        view(&correlation, CorrelationKind::Teleport)?.status,
        CorrelationStatus::Expired
    );
    assert_eq!(
        view(&correlation, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::Accepted
    );
    Ok(())
}

#[test]
fn failed_frame_policy_capacity_and_generation_admission_do_not_burn_highwater()
-> Result<(), String> {
    let mut owner = DeliveryOwner::new(DeliveryLimits {
        maximum_frames: 1,
        ..delivery()?.limits()
    })
    .map_err(show)?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    let mut invalid = limits();
    invalid.maximum_light_array_bytes = 2049;
    assert!(matches!(
        correlation
            .queue_keepalive(&mut owner, 1, 1, 10, invalid)
            .err(),
        Some(CorrelationError::Frame(_))
    ));
    assert_eq!(correlation.clock(), None);
    owner.push(vec![1, 0]).map_err(show)?;
    assert_eq!(
        correlation
            .queue_keepalive(&mut owner, 1, 1, 10, limits())
            .err(),
        Some(CorrelationError::Delivery(DeliveryError::FrameLimit))
    );
    assert_eq!(correlation.clock(), None);
    assert_eq!(correlation.view(CorrelationKind::KeepAlive), None);
    whole(&mut owner)?;
    correlation
        .queue_keepalive(&mut owner, 1, 1, 10, limits())
        .map_err(show)?;
    let mut foreign = delivery()?;
    assert_eq!(
        correlation
            .queue_teleport(&mut foreign, correction(1), 1, 1, limits())
            .err(),
        Some(CorrelationError::WrongGeneration)
    );
    assert!(foreign.is_empty());
    owner.abort();
    assert_eq!(
        correlation
            .queue_teleport(&mut owner, correction(1), 2, 1, limits())
            .err(),
        Some(CorrelationError::Closed)
    );
    assert_eq!(correlation.clock(), Some(1));
    Ok(())
}

#[test]
fn synchronization_stages_both_records_before_missing_evidence_and_then_recovers()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    correlation
        .queue_teleport(&mut owner, correction(1), 0, 10, limits())
        .map_err(show)?;
    let keep = correlation
        .queue_keepalive(&mut owner, 1, 0, 10, limits())
        .map_err(show)?;
    let receipt = whole(&mut owner)?;
    owner.acknowledge(keep, 1).map_err(show)?;
    assert_eq!(
        correlation.sync(&owner, 1).err(),
        Some(CorrelationError::MissingEvidence)
    );
    assert_eq!(
        view(&correlation, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::Queued
    );
    assert_eq!(correlation.clock(), Some(0));
    correlation.completion(&owner, receipt, 1).map_err(show)?;
    correlation.sync(&owner, 2).map_err(show)?;
    assert_eq!(
        view(&correlation, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::PartiallyWritten { written: 1 }
    );
    assert_eq!(
        view(&correlation, CorrelationKind::Teleport)?.status,
        CorrelationStatus::FullyWritten
    );
    Ok(())
}

#[test]
fn closed_owner_sync_terminalizes_active_records_and_foreign_close_cannot_abort()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    correlation
        .queue_teleport(&mut owner, correction(1), 0, 10, limits())
        .map_err(show)?;
    correlation
        .queue_keepalive(&mut owner, 1, 0, 10, limits())
        .map_err(show)?;
    let receipt = whole(&mut owner)?;
    correlation.completion(&owner, receipt, 1).map_err(show)?;
    let mut foreign = delivery()?;
    foreign.push(vec![1, 0]).map_err(show)?;
    assert_eq!(
        correlation.close(&mut foreign, 2).err(),
        Some(CorrelationError::WrongGeneration)
    );
    assert_eq!(foreign.len(), 1);
    assert!(!foreign.is_closed());
    assert_eq!(correlation.clock(), Some(1));
    owner.abort();
    correlation.sync(&owner, 2).map_err(show)?;
    assert!(correlation.is_closed());
    assert_eq!(
        view(&correlation, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::ConnectionClosed
    );
    assert_eq!(
        view(&correlation, CorrelationKind::Teleport)?.status,
        CorrelationStatus::ConnectionClosed
    );
    assert_eq!(
        correlation.completion(&owner, receipt, 3).err(),
        Some(CorrelationError::Closed)
    );
    assert_eq!(
        correlation.accept_serverbound(&owner, accepted(1), 3).err(),
        Some(CorrelationError::Closed)
    );
    assert_eq!(correlation.clock(), Some(2));
    Ok(())
}

#[test]
fn scheduler_receipts_connect_partial_sync_then_whole_completion_and_acceptance()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    correlation
        .queue_keepalive(&mut owner, 7, 0, 10, limits())
        .map_err(show)?;
    let mut transport = Script::new(&[Reply::Bytes(1), Reply::Pending, Reply::All]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 1];
    let mut receipts = [None; 1];
    let report = scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut owner,
                transport: &mut transport,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(
        (
            report.sweep.operations,
            report.sweep.written,
            report.completed_frames
        ),
        (2, 1, 0)
    );
    correlation.sync(&owner, 1).map_err(show)?;
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(7), 1)
            .err(),
        Some(CorrelationError::Undelivered)
    );
    let report = scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut owner,
                transport: &mut transport,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(
        (
            report.sweep.operations,
            report.sweep.written,
            report.completed_frames
        ),
        (1, 9, 1)
    );
    let receipt = receipts[0].ok_or("receipt")?;
    assert_eq!(receipt.slot, 0);
    correlation
        .completion(&owner, receipt.receipt, 2)
        .map_err(show)?;
    assert_eq!(
        correlation
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(7), 3)
            .map_err(show)?
            .status,
        CorrelationStatus::Accepted
    );
    assert_eq!(transport.reads, 0);
    Ok(())
}

#[test]
fn later_fault_cancelled_delivery_and_fresh_generation_do_not_resurrect_evidence()
-> Result<(), String> {
    let mut owner = delivery()?;
    let mut correlation = CorrelationOwner::new(&mut owner).map_err(show)?;
    correlation
        .queue_keepalive(&mut owner, 7, 0, 10, limits())
        .map_err(show)?;
    owner.push(vec![1, 0]).map_err(show)?;
    let mut transport = Script::new(&[Reply::All, Reply::Fault]);
    let mut scheduler = DeliveryScheduler::new();
    let mut events = [None; 1];
    let mut receipts = [None; 2];
    let report = scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut owner,
                transport: &mut transport,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!((report.sweep.written, report.completed_frames), (10, 1));
    let receipt = receipts[0].ok_or("receipt")?.receipt;
    assert_eq!(
        correlation.completion(&owner, receipt, 1).err(),
        Some(CorrelationError::Closed)
    );
    correlation.sync(&owner, 1).map_err(show)?;
    let mut fresh = delivery()?;
    let mut current = CorrelationOwner::new(&mut fresh).map_err(show)?;
    current
        .queue_keepalive(&mut fresh, 7, 0, 10, limits())
        .map_err(show)?;
    assert_eq!(
        current
            .accept_serverbound(&owner, ServerboundPlay::KeepAlive(7), 1)
            .err(),
        Some(CorrelationError::WrongGeneration)
    );
    assert_eq!(current.clock(), Some(0));
    current
        .cancel(CorrelationKind::KeepAlive, 1)
        .map_err(show)?;
    assert_eq!(fresh.len(), 1);
    let mut transport = Script::new(&[Reply::All]);
    let mut receipts = [None; 1];
    scheduler
        .sweep_with_receipts(
            &mut [DeliverySlot {
                owner: &mut fresh,
                transport: &mut transport,
            }],
            budget(),
            &mut events,
            &mut receipts,
        )
        .map_err(show)?;
    assert_eq!(
        current
            .completion(&fresh, receipts[0].ok_or("receipt")?.receipt, 2)
            .err(),
        Some(CorrelationError::Cancelled)
    );
    assert_eq!(
        current
            .accept_serverbound(&fresh, ServerboundPlay::KeepAlive(7), 2)
            .err(),
        Some(CorrelationError::Cancelled)
    );
    current.close(&mut fresh, 2).map_err(show)?;
    assert_eq!(
        view(&current, CorrelationKind::KeepAlive)?.status,
        CorrelationStatus::Cancelled
    );
    assert!(current.is_closed());
    assert_eq!(transport.reads, 0);
    Ok(())
}
