//! Prospective pure receipt/observation integration; never run these bodies here.
use ironleaf_integration::{
    actor_checkpoint::{ActorCheckpointError, ActorHostCheckpointError},
    coordinated_checkpoint::{
        CheckpointRecord, CheckpointStatus, CoordinatedReport, RecordCheckpointError,
        RecordCheckpointReport,
    },
    recovery_plan::{
        ApiAcknowledgement, DirectorySyncCapability, HistoryState, PlannerLimits, RawObservation,
        RecoveryClassification, RecoveryInputs, TargetObservation,
    },
    recovery_receipts::{
        CoordinatedRecoveryError, ReportedReceiptStatus, plan_coordinated_recovery,
    },
};
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{CommitReport, Durability},
    journal::{JournalLimits, JournalPlan, JournalRecord, JournalRecordKind, encode_plan},
};
const AFTER: &[u8] = b"ILAF\x01\0\0\0\0\0\0\0\x01ILAR\x01\0\0\0\0";
const CAPS: JournalLimits = JournalLimits {
    maximum_plan_bytes: 512,
    maximum_mark_bytes: 1024,
    maximum_retained_record_bytes: 128,
    maximum_records: 3,
    chunk: RecordLimits {
        maximum_bytes: 128,
        maximum_entries: 1,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 64,
        maximum_actors: 1,
        maximum_slots_per_actor: 1,
        maximum_total_slots: 1,
    },
};
const PLANNER: PlannerLimits = PlannerLimits {
    maximum_observed_bytes: 2048,
    maximum_targets: 3,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn plan() -> Result<Vec<u8>, String> {
    encode_plan(
        &JournalPlan {
            transaction: 1,
            records: vec![JournalRecord {
                kind: JournalRecordKind::Actors,
                before: None,
                after: AFTER,
            }],
        },
        CAPS,
    )
    .map_err(show)
}
fn inputs<'a>(plan: &'a [u8], targets: &'a [TargetObservation<'a>]) -> RecoveryInputs<'a> {
    RecoveryInputs {
        plan: RawObservation::Bytes(plan),
        mark: RawObservation::Absent,
        targets,
        history: HistoryState::CallerReportedSinglePlan,
        directory_sync: DirectorySyncCapability::Unavailable,
        plan_ack: ApiAcknowledgement::NotReported,
        mark_ack: ApiAcknowledgement::NotReported,
    }
}

#[test]
fn already_visible_owner_rejection_is_retained_without_manufacturing_sync_proof()
-> Result<(), String> {
    let bytes = plan()?;
    let unchanged = bytes.clone();
    let targets = [TargetObservation {
        kind: JournalRecordKind::Actors,
        raw: RawObservation::Bytes(AFTER),
    }];
    let receipt = CommitReport {
        generation: 1,
        durability: Durability::FileAndDirectorySynced,
    };
    let prior = CoordinatedReport {
        records: vec![RecordCheckpointReport {
            record: CheckpointRecord::Actors,
            status: CheckpointStatus::Failed(RecordCheckpointError::Actors(
                ActorHostCheckpointError::CommittedOwnerRejection {
                    report: receipt,
                    error: ActorCheckpointError::StaleCheckpoint,
                },
            )),
        }],
    };
    let result = plan_coordinated_recovery(&inputs(&bytes, &targets), CAPS, PLANNER, &prior)
        .map_err(show)?;
    assert_eq!(
        result.decision.classification,
        RecoveryClassification::AfterObservedUnmarked
    );
    assert_eq!(
        result.reported_receipts[0].status,
        ReportedReceiptStatus::Failed {
            visible: Some(receipt)
        }
    );
    assert_eq!(result.decision.plan_ack, ApiAcknowledgement::NotReported);
    assert_eq!(result.decision.mark_ack, ApiAcknowledgement::NotReported);
    assert!(
        result.decision.actions.block_normal_loading
            && result.decision.actions.retain_dirty_owners
            && result.decision.actions.adaptor_capability_needed
    );
    assert_eq!(bytes, unchanged);
    assert!(prior.records[0].visible_receipt().is_some());
    Ok(())
}

#[test]
fn not_attempted_is_not_observed_absence_and_mismatched_visible_generation_is_rejected()
-> Result<(), String> {
    let bytes = plan()?;
    let targets = [TargetObservation {
        kind: JournalRecordKind::Actors,
        raw: RawObservation::UnknownVisibility,
    }];
    let mut prior = CoordinatedReport {
        records: vec![RecordCheckpointReport {
            record: CheckpointRecord::Actors,
            status: CheckpointStatus::NotAttempted,
        }],
    };
    let result = plan_coordinated_recovery(&inputs(&bytes, &targets), CAPS, PLANNER, &prior)
        .map_err(show)?;
    assert_eq!(
        result.decision.classification,
        RecoveryClassification::UnknownTarget
    );
    assert_eq!(
        result.reported_receipts[0].status,
        ReportedReceiptStatus::NotAttempted
    );
    prior.records[0].status = CheckpointStatus::Committed(CommitReport {
        generation: 1,
        durability: Durability::DirectoryUnconfirmed,
    });
    let result = plan_coordinated_recovery(&inputs(&bytes, &targets), CAPS, PLANNER, &prior)
        .map_err(show)?;
    assert!(result.decision.blocked.record_directory_unconfirmed);
    assert_eq!(result.decision.plan_ack, ApiAcknowledgement::NotReported);
    prior.records[0].status = CheckpointStatus::Committed(CommitReport {
        generation: 2,
        durability: Durability::DirectoryUnconfirmed,
    });
    assert!(matches!(
        plan_coordinated_recovery(&inputs(&bytes, &targets), CAPS, PLANNER, &prior),
        Err(CoordinatedRecoveryError::ReceiptGenerationMismatch {
            kind: JournalRecordKind::Actors,
            expected: 1,
            actual: 2
        })
    ));
    assert_eq!(
        prior.records[0]
            .visible_receipt()
            .map(|receipt| receipt.generation),
        Some(2)
    );
    let none = CoordinatedReport {
        records: Vec::new(),
    };
    assert!(matches!(
        plan_coordinated_recovery(&inputs(&bytes, &targets), CAPS, PLANNER, &none),
        Err(CoordinatedRecoveryError::ReceiptSetMismatch)
    ));
    Ok(())
}
