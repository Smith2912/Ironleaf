//! Independent original recovery observations. No fixture/test/host execution.
use ironleaf_integration::recovery_plan::*;
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::RootMode;
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{CommitReport, Durability},
    journal::{
        JournalLimits, JournalMark, JournalPlan, JournalRecord, JournalRecordKind, encode_mark,
        encode_plan,
    },
    write_chunk_record,
};
use ironleaf_world::ChunkSnapshot;

const CAPS: JournalLimits = JournalLimits {
    maximum_plan_bytes: 2048,
    maximum_mark_bytes: 4096,
    maximum_retained_record_bytes: 1024,
    maximum_records: 3,
    chunk: RecordLimits {
        maximum_bytes: 512,
        maximum_entries: 0,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 256,
        maximum_actors: 1,
        maximum_slots_per_actor: 0,
        maximum_total_slots: 0,
    },
};
const PLANNER: PlannerLimits = PlannerLimits {
    maximum_observed_bytes: 8192,
    maximum_targets: 3,
};
const POSITION: ChunkPos = ChunkPos { x: -1, z: i32::MAX };
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn actor(generation: u64) -> Vec<u8> {
    let mut bytes = b"ILAF\x01".to_vec();
    bytes.extend_from_slice(&generation.to_be_bytes());
    bytes.extend_from_slice(b"ILAR\x01\0\0\0\0");
    bytes
}
fn different_actor_same_generation(generation: u64) -> Vec<u8> {
    let mut bytes = b"ILAF\x01".to_vec();
    bytes.extend_from_slice(&generation.to_be_bytes());
    bytes.extend_from_slice(b"ILAR\x01\0\0\0\x01");
    bytes.extend_from_slice(&[0; 24]); // slot, revision, position.
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&0u32.to_be_bytes());
    bytes
}
fn chunk(generation: u64) -> Result<Vec<u8>, String> {
    let snapshot = ChunkSnapshot {
        position: POSITION,
        default_state: BlockState(0),
        entries: Vec::new(),
    };
    let mut body = vec![0; 512];
    let length =
        write_chunk_record(&snapshot, RootMode::NamedFile, CAPS.chunk, &mut body).map_err(show)?;
    body.truncate(length);
    let mut bytes = b"ILCF\x01".to_vec();
    bytes.extend_from_slice(&generation.to_be_bytes());
    bytes.extend_from_slice(&body);
    Ok(bytes)
}
fn make_plan(before: Option<&[u8]>, after: &[u8], transaction: u64) -> Result<Vec<u8>, String> {
    encode_plan(
        &JournalPlan {
            transaction,
            records: vec![JournalRecord {
                kind: JournalRecordKind::Actors,
                before,
                after,
            }],
        },
        CAPS,
    )
    .map_err(show)
}
fn inputs<'a>(
    plan: RawObservation<'a>,
    mark: RawObservation<'a>,
    targets: &'a [TargetObservation<'a>],
) -> RecoveryInputs<'a> {
    RecoveryInputs {
        plan,
        mark,
        targets,
        history: HistoryState::CallerReportedSinglePlan,
        directory_sync: DirectorySyncCapability::Unavailable,
        plan_ack: ApiAcknowledgement::NotReported,
        mark_ack: ApiAcknowledgement::NotReported,
    }
}
fn blocked(decision: &RecoveryDecision) {
    assert!(
        decision.actions.preserve_evidence
            && decision.actions.retain_dirty_owners
            && decision.actions.block_normal_loading
            && decision.actions.operator_inspect
            && decision.actions.fresh_preparation
            && decision.actions.adaptor_capability_needed
    );
    assert!(decision.blocked.filesystem_adapter_unimplemented);
}

#[test]
fn no_evidence_orphan_and_every_truncated_evidence_prefix_never_grant_authority()
-> Result<(), String> {
    let absent = inputs(RawObservation::Absent, RawObservation::Absent, &[]);
    let decision = evaluate_recovery(&absent, CAPS, PLANNER).map_err(show)?;
    assert_eq!(decision.classification, RecoveryClassification::NoEvidence);
    blocked(&decision);
    let after = actor(1);
    let plan = make_plan(None, &after, 1)?;
    let mark = encode_mark(
        &JournalMark {
            plan_bytes: &plan,
            receipts: vec![CommitReport {
                generation: 1,
                durability: Durability::FileAndDirectorySynced,
            }],
        },
        CAPS,
    )
    .map_err(show)?;
    let orphan = evaluate_recovery(
        &inputs(RawObservation::Absent, RawObservation::Bytes(&mark), &[]),
        CAPS,
        PLANNER,
    )
    .map_err(show)?;
    assert_eq!(
        orphan.classification,
        RecoveryClassification::OrphanEvidence
    );
    assert_eq!(orphan.mark_status, EvidenceStatus::Validated);
    blocked(&orphan);
    for end in 0..plan.len() {
        let decision = evaluate_recovery(
            &inputs(
                RawObservation::Bytes(&plan[..end]),
                RawObservation::Absent,
                &[],
            ),
            CAPS,
            PLANNER,
        )
        .map_err(show)?;
        assert_eq!(
            decision.classification,
            RecoveryClassification::InvalidEvidence
        );
    }
    for end in 0..mark.len() {
        let decision = evaluate_recovery(
            &inputs(
                RawObservation::Absent,
                RawObservation::Bytes(&mark[..end]),
                &[],
            ),
            CAPS,
            PLANNER,
        )
        .map_err(show)?;
        assert_eq!(
            decision.classification,
            RecoveryClassification::InvalidEvidence
        );
    }
    Ok(())
}

#[test]
fn full_validated_bytes_not_generations_determine_before_after_or_conflict() -> Result<(), String> {
    let before = actor(1);
    let after = actor(2);
    let foreign = different_actor_same_generation(2);
    let plan = make_plan(Some(&before), &after, 2)?;
    for (raw, expected, state) in [
        (
            RawObservation::Bytes(before.as_slice()),
            RecoveryClassification::PreparedNotObserved,
            TargetState::Before,
        ),
        (
            RawObservation::Bytes(after.as_slice()),
            RecoveryClassification::AfterObservedUnmarked,
            TargetState::After,
        ),
        (
            RawObservation::Bytes(foreign.as_slice()),
            RecoveryClassification::IdentityConflict,
            TargetState::Conflict,
        ),
        (
            RawObservation::Absent,
            RecoveryClassification::IdentityConflict,
            TargetState::Conflict,
        ),
    ] {
        let targets = [TargetObservation {
            kind: JournalRecordKind::Actors,
            raw,
        }];
        let decision = evaluate_recovery(
            &inputs(
                RawObservation::Bytes(&plan),
                RawObservation::Absent,
                &targets,
            ),
            CAPS,
            PLANNER,
        )
        .map_err(show)?;
        assert_eq!(decision.classification, expected);
        assert_eq!(decision.records[0].state, state);
        blocked(&decision);
    }
    let newly_created = actor(1);
    let plan = make_plan(None, &newly_created, 3)?;
    let targets = [TargetObservation {
        kind: JournalRecordKind::Actors,
        raw: RawObservation::Absent,
    }];
    assert_eq!(
        evaluate_recovery(
            &inputs(
                RawObservation::Bytes(&plan),
                RawObservation::Absent,
                &targets
            ),
            CAPS,
            PLANNER
        )
        .map_err(show)?
        .classification,
        RecoveryClassification::PreparedNotObserved
    );
    Ok(())
}

#[test]
fn canonical_plan_reports_partial_missing_invalid_and_unknown_targets_without_guessing()
-> Result<(), String> {
    let chunk_before = chunk(1)?;
    let chunk_after = chunk(2)?;
    let actor_before = actor(1);
    let actor_after = actor(2);
    let plan = encode_plan(
        &JournalPlan {
            transaction: 4,
            records: vec![
                JournalRecord {
                    kind: JournalRecordKind::Chunk(POSITION),
                    before: Some(&chunk_before),
                    after: &chunk_after,
                },
                JournalRecord {
                    kind: JournalRecordKind::Actors,
                    before: Some(&actor_before),
                    after: &actor_after,
                },
            ],
        },
        CAPS,
    )
    .map_err(show)?;
    let targets = [
        TargetObservation {
            kind: JournalRecordKind::Actors,
            raw: RawObservation::Bytes(&actor_before),
        },
        TargetObservation {
            kind: JournalRecordKind::Chunk(POSITION),
            raw: RawObservation::Bytes(&chunk_after),
        },
    ];
    let decision = evaluate_recovery(
        &inputs(
            RawObservation::Bytes(&plan),
            RawObservation::Absent,
            &targets,
        ),
        CAPS,
        PLANNER,
    )
    .map_err(show)?;
    assert_eq!(
        decision.classification,
        RecoveryClassification::PartialObserved
    );
    assert_eq!(
        decision.records[0],
        RecordDecision {
            kind: JournalRecordKind::Chunk(POSITION),
            state: TargetState::After
        }
    );
    assert_eq!(decision.records[1].state, TargetState::Before);
    let missing = [targets[1]];
    let decision = evaluate_recovery(
        &inputs(
            RawObservation::Bytes(&plan),
            RawObservation::Absent,
            &missing,
        ),
        CAPS,
        PLANNER,
    )
    .map_err(show)?;
    assert_eq!(
        decision.classification,
        RecoveryClassification::ObservationIncomplete
    );
    assert_eq!(decision.records[1].state, TargetState::Unknown);
    for raw in [
        RawObservation::Unreadable,
        RawObservation::UnsafePath,
        RawObservation::UnknownVisibility,
        RawObservation::Bytes(b"bad"),
    ] {
        let targets = [
            TargetObservation {
                kind: JournalRecordKind::Chunk(POSITION),
                raw,
            },
            targets[0],
        ];
        let decision = evaluate_recovery(
            &inputs(
                RawObservation::Bytes(&plan),
                RawObservation::Absent,
                &targets,
            ),
            CAPS,
            PLANNER,
        )
        .map_err(show)?;
        assert_eq!(
            decision.classification,
            RecoveryClassification::UnknownTarget
        );
        assert!(matches!(
            decision.records[0].state,
            TargetState::Unknown | TargetState::Invalid
        ));
        blocked(&decision);
    }
    Ok(())
}

#[test]
fn matching_mark_caller_acknowledgements_and_capability_never_remove_blocked_actions()
-> Result<(), String> {
    let before = actor(1);
    let after = actor(2);
    let plan = make_plan(Some(&before), &after, 5)?;
    let targets = [TargetObservation {
        kind: JournalRecordKind::Actors,
        raw: RawObservation::Bytes(&after),
    }];
    for durability in [
        Durability::DirectoryUnconfirmed,
        Durability::FileAndDirectorySynced,
    ] {
        let mark = encode_mark(
            &JournalMark {
                plan_bytes: &plan,
                receipts: vec![CommitReport {
                    generation: 2,
                    durability,
                }],
            },
            CAPS,
        )
        .map_err(show)?;
        let mut reported = inputs(
            RawObservation::Bytes(&plan),
            RawObservation::Bytes(&mark),
            &targets,
        );
        reported.directory_sync = DirectorySyncCapability::CallerReportedApiAvailable;
        reported.plan_ack = ApiAcknowledgement::CallerReportedFileAndDirectory;
        reported.mark_ack = ApiAcknowledgement::CallerReportedFileAndDirectory;
        let decision = evaluate_recovery(&reported, CAPS, PLANNER).map_err(show)?;
        assert_eq!(
            decision.classification,
            RecoveryClassification::MarkedAfterObserved
        );
        blocked(&decision);
        assert!(!decision.blocked.directory_sync_unavailable);
        assert!(!decision.blocked.plan_ack_not_reported);
        assert!(!decision.blocked.mark_ack_not_reported);
        assert_eq!(
            decision.blocked.record_directory_unconfirmed,
            durability == Durability::DirectoryUnconfirmed
        );
    }
    let other_plan = make_plan(Some(&before), &after, 6)?;
    let mismatched = encode_mark(
        &JournalMark {
            plan_bytes: &other_plan,
            receipts: vec![CommitReport {
                generation: 2,
                durability: Durability::FileAndDirectorySynced,
            }],
        },
        CAPS,
    )
    .map_err(show)?;
    let decision = evaluate_recovery(
        &inputs(
            RawObservation::Bytes(&plan),
            RawObservation::Bytes(&mismatched),
            &targets,
        ),
        CAPS,
        PLANNER,
    )
    .map_err(show)?;
    assert_eq!(decision.mark_status, EvidenceStatus::Validated);
    assert_eq!(
        decision.classification,
        RecoveryClassification::InvalidEvidence
    );
    blocked(&decision);
    Ok(())
}

#[test]
fn history_uncertainty_and_exact_target_set_errors_preserve_explicit_inputs() -> Result<(), String>
{
    let after = actor(1);
    let plan = make_plan(None, &after, 7)?;
    let targets = [TargetObservation {
        kind: JournalRecordKind::Actors,
        raw: RawObservation::Bytes(&after),
    }];
    for (history, expected) in [
        (
            HistoryState::Unknown,
            RecoveryClassification::ObservationIncomplete,
        ),
        (
            HistoryState::CallerReportedOverlap,
            RecoveryClassification::AmbiguousHistory,
        ),
    ] {
        let mut observed = inputs(
            RawObservation::Bytes(&plan),
            RawObservation::Absent,
            &targets,
        );
        observed.history = history;
        let decision = evaluate_recovery(&observed, CAPS, PLANNER).map_err(show)?;
        assert_eq!(decision.history, history);
        assert_eq!(decision.classification, expected);
        assert!(decision.blocked.history_uncertain);
    }
    for raw in [
        RawObservation::Unreadable,
        RawObservation::UnsafePath,
        RawObservation::UnknownVisibility,
    ] {
        assert_eq!(
            evaluate_recovery(
                &inputs(raw, RawObservation::Absent, &targets),
                CAPS,
                PLANNER
            )
            .map_err(show)?
            .classification,
            RecoveryClassification::ObservationIncomplete
        );
    }
    let duplicate = [targets[0], targets[0]];
    assert!(matches!(
        evaluate_recovery(
            &inputs(
                RawObservation::Bytes(&plan),
                RawObservation::Absent,
                &duplicate
            ),
            CAPS,
            PLANNER
        ),
        Err(PlannerError::DuplicateTarget)
    ));
    let extra = [
        targets[0],
        TargetObservation {
            kind: JournalRecordKind::Chunk(POSITION),
            raw: RawObservation::Absent,
        },
    ];
    assert!(matches!(
        evaluate_recovery(
            &inputs(RawObservation::Bytes(&plan), RawObservation::Absent, &extra),
            CAPS,
            PLANNER
        ),
        Err(PlannerError::UnexpectedTarget)
    ));
    assert_eq!(targets[0].raw, RawObservation::Bytes(&after));
    Ok(())
}

#[test]
fn complete_observation_bytes_count_mark_duplication_and_caps_before_parsing() -> Result<(), String>
{
    let after = actor(1);
    let plan = make_plan(None, &after, 8)?;
    let mark = encode_mark(
        &JournalMark {
            plan_bytes: &plan,
            receipts: vec![CommitReport {
                generation: 1,
                durability: Durability::DirectoryUnconfirmed,
            }],
        },
        CAPS,
    )
    .map_err(show)?;
    let targets = [TargetObservation {
        kind: JournalRecordKind::Actors,
        raw: RawObservation::Bytes(&after),
    }];
    let observed = inputs(
        RawObservation::Bytes(&plan),
        RawObservation::Bytes(&mark),
        &targets,
    );
    let exact = plan.len() + mark.len() + after.len();
    assert_eq!(
        evaluate_recovery(
            &observed,
            CAPS,
            PlannerLimits {
                maximum_observed_bytes: exact,
                maximum_targets: 1
            }
        )
        .map_err(show)?
        .classification,
        RecoveryClassification::MarkedAfterObserved
    );
    assert!(matches!(
        evaluate_recovery(
            &observed,
            CAPS,
            PlannerLimits {
                maximum_observed_bytes: exact - 1,
                maximum_targets: 1
            }
        ),
        Err(PlannerError::ObservationLimit)
    ));
    assert!(matches!(
        evaluate_recovery(
            &observed,
            JournalLimits {
                maximum_plan_bytes: plan.len() - 1,
                ..CAPS
            },
            PLANNER
        ),
        Err(PlannerError::ObservationLimit)
    ));
    assert!(matches!(
        evaluate_recovery(
            &observed,
            CAPS,
            PlannerLimits {
                maximum_targets: 0,
                ..PLANNER
            }
        ),
        Err(PlannerError::TargetLimit)
    ));
    assert!(matches!(
        evaluate_recovery(
            &observed,
            CAPS,
            PlannerLimits {
                maximum_targets: 4,
                ..PLANNER
            }
        ),
        Err(PlannerError::InvalidLimits)
    ));
    assert_eq!(
        evaluate_recovery(
            &inputs(RawObservation::Absent, RawObservation::Absent, &[]),
            CAPS,
            PlannerLimits {
                maximum_observed_bytes: 0,
                maximum_targets: 0
            }
        )
        .map_err(show)?
        .classification,
        RecoveryClassification::NoEvidence
    );
    Ok(())
}
