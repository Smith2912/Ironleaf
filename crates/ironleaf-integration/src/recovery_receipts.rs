//! Read-only connection of M21 partial receipts to M25 inspection proposals.
//! Caller-provided receipts and observations are not physical durability proof.
use crate::{
    coordinated_checkpoint::{CheckpointRecord, CheckpointStatus, CoordinatedReport},
    recovery_plan::{
        EvidenceStatus, PlannerError, PlannerLimits, RawObservation, RecoveryDecision,
        RecoveryInputs, evaluate_recovery,
    },
};
use ironleaf_storage::{
    host::CommitReport,
    journal::{JournalError, JournalLimits, JournalRecordKind, decode_plan, envelope_generation},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportedReceiptStatus {
    Committed(CommitReport),
    Failed { visible: Option<CommitReport> },
    NotAttempted,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportedRecordReceipt {
    pub kind: JournalRecordKind,
    pub status: ReportedReceiptStatus,
}
#[derive(Debug)]
pub struct CoordinatedRecoveryDecision {
    pub decision: RecoveryDecision,
    pub reported_receipts: Vec<ReportedRecordReceipt>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinatedRecoveryError {
    Planner(PlannerError),
    Journal(JournalError),
    ReceiptLimit,
    ReceiptSetMismatch,
    ReceiptOrder,
    DuplicateReceipt,
    AllocationCapacity,
    ReceiptGenerationMismatch {
        kind: JournalRecordKind,
        expected: u64,
        actual: u64,
    },
}
fn kind(record: CheckpointRecord) -> JournalRecordKind {
    match record {
        CheckpointRecord::Chunk(position) => JournalRecordKind::Chunk(position),
        CheckpointRecord::Actors => JournalRecordKind::Actors,
    }
}

/// Borrows all byte/receipt inputs. It consumes no world, actors, dirty owner or file.
/// None on a failed receipt is unknown visibility, never a no-write assertion.
/// Record receipts cannot synthesize plan/mark sync acknowledgements or execute rights.
pub fn plan_coordinated_recovery(
    inputs: &RecoveryInputs<'_>,
    journal_limits: JournalLimits,
    planner_limits: PlannerLimits,
    receipts: &CoordinatedReport,
) -> Result<CoordinatedRecoveryDecision, CoordinatedRecoveryError> {
    if receipts.records.len() > 3 || receipts.records.len() > planner_limits.maximum_targets {
        return Err(CoordinatedRecoveryError::ReceiptLimit);
    }
    if receipts.records.len() != inputs.targets.len() {
        return Err(CoordinatedRecoveryError::ReceiptSetMismatch);
    }
    let mut previous = None;
    for (index, record) in receipts.records.iter().enumerate() {
        let current = kind(record.record);
        if receipts.records[..index]
            .iter()
            .any(|earlier| kind(earlier.record) == current)
        {
            return Err(CoordinatedRecoveryError::DuplicateReceipt);
        }
        if let Some(previous) = previous {
            match (previous, current) {
                (JournalRecordKind::Chunk(a), JournalRecordKind::Chunk(b)) if a < b => (),
                (JournalRecordKind::Chunk(_), JournalRecordKind::Actors) => (),
                _ => return Err(CoordinatedRecoveryError::ReceiptOrder),
            }
        }
        previous = Some(current);
        if !inputs.targets.iter().any(|target| target.kind == current) {
            return Err(CoordinatedRecoveryError::ReceiptSetMismatch);
        }
    }
    let mut decision = evaluate_recovery(inputs, journal_limits, planner_limits)
        .map_err(CoordinatedRecoveryError::Planner)?;
    if decision.plan_status == EvidenceStatus::Validated {
        let RawObservation::Bytes(bytes) = inputs.plan else {
            return Err(CoordinatedRecoveryError::Journal(
                JournalError::InvalidEnvelope,
            ));
        };
        let plan = decode_plan(bytes, journal_limits).map_err(CoordinatedRecoveryError::Journal)?;
        if !plan
            .records
            .iter()
            .map(|record| record.kind)
            .eq(receipts.records.iter().map(|record| kind(record.record)))
        {
            return Err(CoordinatedRecoveryError::ReceiptSetMismatch);
        }
        for (record, receipt) in plan.records.iter().zip(&receipts.records) {
            if let Some(visible) = receipt.visible_receipt() {
                let expected = envelope_generation(record.kind, record.after, journal_limits)
                    .map_err(CoordinatedRecoveryError::Journal)?;
                if visible.generation != expected {
                    return Err(CoordinatedRecoveryError::ReceiptGenerationMismatch {
                        kind: record.kind,
                        expected,
                        actual: visible.generation,
                    });
                }
            }
        }
    }
    let mut reported_receipts = Vec::new();
    reported_receipts
        .try_reserve_exact(receipts.records.len())
        .map_err(|_| CoordinatedRecoveryError::AllocationCapacity)?;
    for record in &receipts.records {
        if record.visible_receipt().is_some_and(|report| {
            report.durability == ironleaf_storage::host::Durability::DirectoryUnconfirmed
        }) {
            decision.blocked.record_directory_unconfirmed = true;
        }
        let status = match record.status {
            CheckpointStatus::Committed(report) => ReportedReceiptStatus::Committed(report),
            CheckpointStatus::Failed(_) => ReportedReceiptStatus::Failed {
                visible: record.visible_receipt(),
            },
            CheckpointStatus::NotAttempted => ReportedReceiptStatus::NotAttempted,
        };
        reported_receipts.push(ReportedRecordReceipt {
            kind: kind(record.record),
            status,
        });
    }
    Ok(CoordinatedRecoveryDecision {
        decision,
        reported_receipts,
    })
}
