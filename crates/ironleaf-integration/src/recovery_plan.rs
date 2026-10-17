//! Pure bounded observations and decisions; no recovery execution authority.
use ironleaf_storage::journal::{
    JournalError, JournalLimits, JournalRecordKind, decode_mark, decode_plan, envelope_generation,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawObservation<'a> {
    Absent,
    Bytes(&'a [u8]),
    Unreadable,
    UnsafePath,
    UnknownVisibility,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetObservation<'a> {
    pub kind: JournalRecordKind,
    pub raw: RawObservation<'a>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryState {
    CallerReportedSinglePlan,
    Unknown,
    CallerReportedOverlap,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectorySyncCapability {
    Unavailable,
    CallerReportedApiAvailable,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiAcknowledgement {
    NotReported,
    CallerReportedFileAndDirectory,
}
#[derive(Debug)]
pub struct RecoveryInputs<'a> {
    pub plan: RawObservation<'a>,
    pub mark: RawObservation<'a>,
    pub targets: &'a [TargetObservation<'a>],
    pub history: HistoryState,
    pub directory_sync: DirectorySyncCapability,
    pub plan_ack: ApiAcknowledgement,
    pub mark_ack: ApiAcknowledgement,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannerLimits {
    pub maximum_observed_bytes: usize,
    pub maximum_targets: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannerError {
    InvalidLimits,
    ObservationLimit,
    TargetLimit,
    SizeOverflow,
    DuplicateTarget,
    UnexpectedTarget,
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryClassification {
    NoEvidence,
    OrphanEvidence,
    InvalidEvidence,
    PreparedNotObserved,
    PartialObserved,
    AfterObservedUnmarked,
    MarkedAfterObserved,
    IdentityConflict,
    UnknownTarget,
    AmbiguousHistory,
    ObservationIncomplete,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetState {
    Before,
    After,
    Conflict,
    Unknown,
    Invalid,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordDecision {
    pub kind: JournalRecordKind,
    pub state: TargetState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceStatus {
    Absent,
    Validated,
    Invalid(JournalError),
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryActions {
    pub preserve_evidence: bool,
    pub retain_dirty_owners: bool,
    pub block_normal_loading: bool,
    pub operator_inspect: bool,
    pub fresh_preparation: bool,
    pub adaptor_capability_needed: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockedReasons {
    pub filesystem_adapter_unimplemented: bool,
    pub directory_sync_unavailable: bool,
    pub plan_ack_not_reported: bool,
    pub mark_ack_not_reported: bool,
    pub history_uncertain: bool,
    pub observations_or_identity_unresolved: bool,
    pub record_directory_unconfirmed: bool,
}
#[derive(Debug)]
pub struct RecoveryDecision {
    pub classification: RecoveryClassification,
    pub records: Vec<RecordDecision>,
    pub actions: RecoveryActions,
    pub blocked: BlockedReasons,
    pub history: HistoryState,
    pub directory_sync: DirectorySyncCapability,
    pub plan_ack: ApiAcknowledgement,
    pub mark_ack: ApiAcknowledgement,
    pub plan_status: EvidenceStatus,
    pub mark_status: EvidenceStatus,
}

fn bytes(raw: RawObservation<'_>) -> usize {
    if let RawObservation::Bytes(bytes) = raw {
        bytes.len()
    } else {
        0
    }
}
fn unknown(raw: RawObservation<'_>) -> bool {
    matches!(
        raw,
        RawObservation::Unreadable | RawObservation::UnsafePath | RawObservation::UnknownVisibility
    )
}
fn kind_order(left: JournalRecordKind, right: JournalRecordKind) -> std::cmp::Ordering {
    match (left, right) {
        (JournalRecordKind::Chunk(left), JournalRecordKind::Chunk(right)) => left.cmp(&right),
        (JournalRecordKind::Chunk(_), JournalRecordKind::Actors) => std::cmp::Ordering::Less,
        (JournalRecordKind::Actors, JournalRecordKind::Chunk(_)) => std::cmp::Ordering::Greater,
        (JournalRecordKind::Actors, JournalRecordKind::Actors) => std::cmp::Ordering::Equal,
    }
}

/// All borrowed observations remain caller-owned on every result/error.
/// Reported capability/acks are labels, never proof or permission to execute/load.
pub fn evaluate_recovery(
    inputs: &RecoveryInputs<'_>,
    journal: JournalLimits,
    limits: PlannerLimits,
) -> Result<RecoveryDecision, PlannerError> {
    if limits.maximum_targets > 3 {
        return Err(PlannerError::InvalidLimits);
    }
    if inputs.targets.len() > limits.maximum_targets {
        return Err(PlannerError::TargetLimit);
    }
    if bytes(inputs.plan) > journal.maximum_plan_bytes
        || bytes(inputs.mark) > journal.maximum_mark_bytes
    {
        return Err(PlannerError::ObservationLimit);
    }
    let mut total = bytes(inputs.plan)
        .checked_add(bytes(inputs.mark))
        .ok_or(PlannerError::SizeOverflow)?;
    for (index, target) in inputs.targets.iter().enumerate() {
        if inputs.targets[..index]
            .iter()
            .any(|previous| previous.kind == target.kind)
        {
            return Err(PlannerError::DuplicateTarget);
        }
        total = total
            .checked_add(bytes(target.raw))
            .ok_or(PlannerError::SizeOverflow)?;
    }
    if total > limits.maximum_observed_bytes {
        return Err(PlannerError::ObservationLimit);
    }

    let (plan_status, plan) = match inputs.plan {
        RawObservation::Absent => (EvidenceStatus::Absent, None),
        RawObservation::Bytes(bytes) => match decode_plan(bytes, journal) {
            Ok(plan) => (EvidenceStatus::Validated, Some(plan)),
            Err(JournalError::AllocationCapacity) => return Err(PlannerError::AllocationCapacity),
            Err(error) => (EvidenceStatus::Invalid(error), None),
        },
        _ => (EvidenceStatus::Unknown, None),
    };
    let (mark_status, mark) = match inputs.mark {
        RawObservation::Absent => (EvidenceStatus::Absent, None),
        RawObservation::Bytes(bytes) => match decode_mark(bytes, journal) {
            Ok(mark) => (EvidenceStatus::Validated, Some(mark)),
            Err(JournalError::AllocationCapacity) => return Err(PlannerError::AllocationCapacity),
            Err(error) => (EvidenceStatus::Invalid(error), None),
        },
        _ => (EvidenceStatus::Unknown, None),
    };
    // Full exact embedded plan comparison, not transaction/generation-only matching.
    let mark_mismatch = match (&mark, inputs.plan) {
        (Some(mark), RawObservation::Bytes(bytes)) => mark.plan_bytes != bytes,
        _ => false,
    };
    let report_count = plan
        .as_ref()
        .map_or(inputs.targets.len(), |plan| plan.records.len());
    if report_count > limits.maximum_targets {
        return Err(PlannerError::TargetLimit);
    }
    let mut records = Vec::new();
    records
        .try_reserve_exact(report_count)
        .map_err(|_| PlannerError::AllocationCapacity)?;
    let mut incomplete = false;
    let mut target_unknown = false;
    let mut target_invalid = false;
    if let Some(plan) = &plan {
        if inputs
            .targets
            .iter()
            .any(|target| !plan.records.iter().any(|record| record.kind == target.kind))
        {
            return Err(PlannerError::UnexpectedTarget);
        }
        for record in &plan.records {
            let observed = inputs
                .targets
                .iter()
                .find(|target| target.kind == record.kind);
            let state = match observed.map(|target| target.raw) {
                None => {
                    incomplete = true;
                    TargetState::Unknown
                }
                Some(RawObservation::Absent) => {
                    if record.before.is_none() {
                        TargetState::Before
                    } else {
                        TargetState::Conflict
                    }
                }
                Some(RawObservation::Bytes(bytes)) => {
                    let validated = match envelope_generation(record.kind, bytes, journal) {
                        Err(JournalError::AllocationCapacity) => {
                            return Err(PlannerError::AllocationCapacity);
                        }
                        result => result.is_ok(),
                    };
                    if !validated {
                        target_invalid = true;
                        TargetState::Invalid
                    } else if bytes == record.after {
                        TargetState::After
                    } else if record.before == Some(bytes) {
                        TargetState::Before
                    } else {
                        TargetState::Conflict
                    }
                }
                Some(_) => {
                    target_unknown = true;
                    TargetState::Unknown
                }
            };
            records.push(RecordDecision {
                kind: record.kind,
                state,
            });
        }
    } else {
        // Without a valid plan no BEFORE/AFTER comparison can be established.
        for target in inputs.targets {
            let state = match target.raw {
                RawObservation::Bytes(bytes) => {
                    match envelope_generation(target.kind, bytes, journal) {
                        Err(JournalError::AllocationCapacity) => {
                            return Err(PlannerError::AllocationCapacity);
                        }
                        Err(_) => {
                            target_invalid = true;
                            TargetState::Invalid
                        }
                        Ok(_) => TargetState::Unknown,
                    }
                }
                raw if unknown(raw) => {
                    target_unknown = true;
                    TargetState::Unknown
                }
                _ => TargetState::Unknown,
            };
            records.push(RecordDecision {
                kind: target.kind,
                state,
            });
        }
        records.sort_unstable_by(|left, right| kind_order(left.kind, right.kind));
    }
    let classification = if matches!(plan_status, EvidenceStatus::Invalid(_))
        || matches!(mark_status, EvidenceStatus::Invalid(_))
        || mark_mismatch
    {
        RecoveryClassification::InvalidEvidence
    } else if inputs.history == HistoryState::CallerReportedOverlap {
        RecoveryClassification::AmbiguousHistory
    } else if inputs.history == HistoryState::Unknown
        || matches!(plan_status, EvidenceStatus::Unknown)
        || matches!(mark_status, EvidenceStatus::Unknown)
        || incomplete
    {
        RecoveryClassification::ObservationIncomplete
    } else if target_unknown || target_invalid {
        RecoveryClassification::UnknownTarget
    } else if records
        .iter()
        .any(|record| record.state == TargetState::Conflict)
    {
        RecoveryClassification::IdentityConflict
    } else if plan.is_none() {
        if mark.is_some() {
            RecoveryClassification::OrphanEvidence
        } else {
            RecoveryClassification::NoEvidence
        }
    } else if records
        .iter()
        .all(|record| record.state == TargetState::Before)
    {
        RecoveryClassification::PreparedNotObserved
    } else if records
        .iter()
        .all(|record| record.state == TargetState::After)
    {
        if mark.is_some() {
            RecoveryClassification::MarkedAfterObserved
        } else {
            RecoveryClassification::AfterObservedUnmarked
        }
    } else {
        RecoveryClassification::PartialObserved
    };
    Ok(RecoveryDecision {
        classification,
        records,
        actions: RecoveryActions {
            preserve_evidence: true,
            retain_dirty_owners: true,
            block_normal_loading: true,
            operator_inspect: true,
            fresh_preparation: true,
            adaptor_capability_needed: true,
        },
        blocked: BlockedReasons {
            filesystem_adapter_unimplemented: true,
            directory_sync_unavailable: inputs.directory_sync
                == DirectorySyncCapability::Unavailable,
            plan_ack_not_reported: inputs.plan_ack == ApiAcknowledgement::NotReported,
            mark_ack_not_reported: inputs.mark_ack == ApiAcknowledgement::NotReported,
            history_uncertain: inputs.history != HistoryState::CallerReportedSinglePlan,
            observations_or_identity_unresolved: !matches!(
                classification,
                RecoveryClassification::PreparedNotObserved
                    | RecoveryClassification::AfterObservedUnmarked
                    | RecoveryClassification::MarkedAfterObserved
            ),
            record_directory_unconfirmed: mark.as_ref().is_some_and(|mark| {
                mark.receipts.iter().any(|receipt| {
                    receipt.durability == ironleaf_storage::host::Durability::DirectoryUnconfirmed
                })
            }),
        },
        history: inputs.history,
        directory_sync: inputs.directory_sync,
        plan_ack: inputs.plan_ack,
        mark_ack: inputs.mark_ack,
        plan_status,
        mark_status,
    })
}
