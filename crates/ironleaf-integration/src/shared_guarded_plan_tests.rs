// Structural synthetic V2 guard coverage only. No reference values are qualified,
// no frames are delivered, and no Ready/output-retirement capability is created.
// Include in the existing shared-alpha Unix bundle fixture module.
#[cfg(feature = "shared-snapshot-renderer")]
mod guarded_initial_plan_tests {
    use super::*;
    use crate::{
        loading_chunk::{
            CHUNK_CELLS, CandidateChunkLimits, FINITE_CHUNK_COMPARISONS, FiniteCandidateChunkLimits,
        },
        section_projection::{ProjectionCredits, StateMapping},
        shared_initial_plan::{InitialPlanError, InitialPlanLimits},
        survival_projection::FiniteSurvivalBindings,
    };
    use ironleaf_java::{
        core_profile::CandidateCoreProfile, gameplay::GameplayLimits,
        gameplay_inventory::InventoryLimits,
    };

    const NEIGHBOR_CELLS: usize = 4160;
    const NEIGHBOR_COMPARISONS: usize = 1_049_088;
    const WIRES: [i32; 7] = [201, 202, 203, 204, 205, 206, 207];
    fn show(error: impl core::fmt::Debug) -> String {
        format!("{error:?}")
    }

    pub(super) fn fixture_for_plan() -> Result<SharedAlphaRecordV2, String> {
        let mut saved = bridge_v2_fixture();
        let core = CandidateCoreProfile::new().map_err(show)?;
        saved.policy.dimension_id = core
            .id("minecraft:dimension_type", "minecraft:overworld")
            .map_err(show)?
            .wire_id();
        saved.policy.biome_id = core
            .id("minecraft:worldgen/biome", "minecraft:plains")
            .map_err(show)?
            .wire_id();
        // Rehouse the actual retained table stack BEFORE initializing this exact
        // isolated store. This preserves mass and permits two ordinary peers;
        // production recovery admission is not changed or bypassed.
        let value = saved.record.table[0].take().ok_or("missing table source")?;
        if saved.record.playable.actors.entries[0].inventory[9].is_some() {
            return Err("fixture destination occupied".into());
        }
        saved.record.playable.actors.entries[0].inventory[9] = Some(value);
        saved.record.table_owner = None;
        validate_shared_alpha_record(&saved.record, checkpoint_limits()).map_err(show)?;
        Ok(saved)
    }

    pub(super) fn bindings(
        saved: &SharedAlphaRecordV2,
        wires: [i32; 7],
    ) -> Result<FiniteSurvivalBindings, String> {
        let profile = shared_motion_policy(saved)?.profile();
        let maps: Vec<_> = saved
            .record
            .profile
            .states
            .iter()
            .enumerate()
            .map(|(index, state)| {
                Ok(StateMapping {
                    state: *state,
                    external_id: i32::try_from(index).map_err(show)?,
                })
            })
            .collect::<Result<_, String>>()?;
        // Finite constructor and real source profile, not qualified native IDs.
        FiniteSurvivalBindings::new(profile, wires, &maps).map_err(show)
    }

    pub(super) fn declaration(player: HostPlayerKey, entity: i32) -> SharedResidentDeclaration {
        SharedResidentDeclaration::new(
            player,
            entity,
            WIRES,
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
    }

    pub(super) fn limits() -> InitialPlanLimits {
        InitialPlanLimits {
            maximum_frames: 24,
            maximum_framed_bytes: 2_000_000,
            maximum_frame_body_bytes: 131_077,
            maximum_length_prefix_bytes: 5,
            center: FiniteCandidateChunkLimits {
                maximum_output_bytes: 131_072,
                maximum_cells: CHUNK_CELLS,
                maximum_comparisons: FINITE_CHUNK_COMPARISONS,
            },
            neighbor: CandidateChunkLimits {
                maximum_output_bytes: 131_072,
                maximum_cells: NEIGHBOR_CELLS,
                maximum_comparisons: NEIGHBOR_COMPARISONS,
            },
        }
    }

    pub(super) fn credits(bindings: &FiniteSurvivalBindings) -> ProjectionCredits {
        ProjectionCredits {
            cells: NEIGHBOR_CELLS + CHUNK_CELLS + 7,
            comparisons: NEIGHBOR_COMPARISONS + CHUNK_CELLS * bindings.map().len() + 13,
        }
    }

    fn decode(frame: &[u8]) -> Result<(i32, &[u8]), String> {
        let value = ironleaf_wire::frame::decode_uncompressed(
            frame,
            ironleaf_wire::frame::FrameLimits {
                maximum_body_bytes: 131_077,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("incomplete frame")?;
        assert_eq!(value.consumed, frame.len());
        Ok((value.id, value.payload))
    }

    fn correction(
        guard: &mut shared_model_api::PreparedV2LoadingGuard<'_>,
    ) -> Result<crate::teleport_pending::PendingTeleport, String> {
        Ok(guard
            .prepare_initial_correction()
            .map_err(show)?
            .candidate_for_test())
    }

    fn release_unpublished(
        owner: &mut SharedAlphaOwner,
        issuer: &SharedV2LoadingIssuer,
        handle: SharedV2LoadingHandle,
    ) -> Result<(), String> {
        let mut custody = Some(handle);
        owner
            .rollback_v2_loading_peer(issuer, &mut custody)
            .map_err(show)?;
        assert!(custody.is_none());
        Ok(())
    }

    #[test]
    fn actual_two_peer_plans_have_ordered_heads_correction_and_nine_columns() -> Result<(), String>
    {
        let root = temp_root()?;
        let saved = fixture_for_plan()?;
        let mappings = bindings(&saved, WIRES)?;
        let (mut owner, issuer) = SharedAlphaOwner::resume_v2_loading(
            bridge_v2_bundle(&root, saved.clone())?,
            shared_motion_policy(&saved)?,
        )
        .map_err(|_| "resume")?;
        let first = owner
            .reserve_v2_loading_peer(&issuer, declaration(owner.players[0].identity, 3))
            .map_err(show)?;
        let second = owner
            .reserve_v2_loading_peer(&issuer, declaration(owner.players[1].identity, 4))
            .map_err(show)?;
        let before = peer_test_state(&owner)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        for (handle, resident, entity) in [(&first, 0, 3), (&second, 1, 4)] {
            let heads = owner.players[resident]
                .peer
                .as_ref()
                .ok_or("peer")?
                .initial_loading_packets()
                .ok_or("heads")?;
            assert_eq!(heads.len(), 2);
            let mut guard = owner.prepare_v2_loading_guard(handle).map_err(show)?;
            let motion = *guard.motion();
            let pending = correction(&mut guard)?;
            assert_eq!(pending.id(), 1);
            let count = guard.packet_count();
            let lengths = guard.packet_lengths();
            let (frames, framed_bytes) = {
                let plan = guard
                    .prepare_initial_plan(&mappings, limits(), credits(&mappings))
                    .map_err(show)?;
                assert_eq!(plan.frame_count(), 24);
                assert_eq!(
                    plan.remaining_credits(),
                    ProjectionCredits {
                        cells: 7,
                        comparisons: 13
                    }
                );
                let frames = plan.frames_for_test().to_vec();
                assert_eq!(
                    plan.framed_bytes(),
                    frames.iter().map(Vec::len).sum::<usize>()
                );
                (frames, plan.framed_bytes())
            };
            // Inspect actual encoded frames; expected order is independently
            // written here, rather than copied from the builder's roles helper.
            let expected_ids = [
                0x32, 0x0a, 0x41, 0x6b, 0x49, 0x2c, 0x73, 0x63, 0x27, 0x82, 0x83, 0x60, 0x12, 0x0c,
                0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x0b,
            ];
            for (frame, expected) in frames.iter().zip(expected_ids) {
                assert_eq!(decode(frame)?.0, expected);
            }
            let (_, join_payload) = decode(&frames[0])?;
            let join = ironleaf_java::join::decode_join(
                join_payload,
                ironleaf_java::join::JoinLimits {
                    maximum_payload_bytes: 1024,
                    maximum_dimensions: 4,
                    maximum_identifier_bytes: 128,
                },
            )
            .map_err(show)?;
            assert_eq!(join.fields().player_id, entity);
            assert_eq!(join.fields().maximum_players, 2);
            assert_eq!(join.fields().spawn.seed, saved.policy.join_seed);
            assert_eq!(decode(&frames[3])?.1, heads.as_slice()[1].bytes());
            assert_eq!(decode(&frames[12])?.1, heads.as_slice()[0].bytes());
            let (_, payload) = decode(&frames[4])?;
            let teleport = ironleaf_java::teleport::decode_correction(
                payload,
                ironleaf_java::teleport::TeleportLimits {
                    maximum_payload_bytes: 80,
                },
            )
            .map_err(show)?;
            assert_eq!(teleport.id, pending.id());
            assert_eq!(teleport.state.position, pending.position());
            assert_eq!(teleport.state.delta, pending.velocity());
            assert_eq!(teleport.flags, 0);
            assert_eq!(
                [teleport.state.yaw, teleport.state.pitch],
                pending.rotation()
            );
            let expected_columns: [(i32, i32); 9] = [
                (0, 0),
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ];
            for (frame, (x, z)) in frames[14..23].iter().zip(expected_columns) {
                let (_, payload) = decode(frame)?;
                assert_eq!(payload.get(..4).ok_or("missing chunk x")?, x.to_be_bytes());
                assert_eq!(payload.get(4..8).ok_or("missing chunk z")?, z.to_be_bytes());
            }
            assert_eq!(decode(&frames[13])?.1, &[]);
            assert_eq!(decode(&frames[23])?.1, &[9]);
            assert_eq!(guard.packet_count(), count);
            assert_eq!(guard.packet_lengths(), lengths);
            assert_eq!(*guard.motion(), motion);
            assert_eq!(correction(&mut guard)?, pending);
            // Dropping the complete plan leaves heads and correction unspent:
            // the retry must reproduce every framed byte, including teleport ID.
            let retry = guard
                .prepare_initial_plan(&mappings, limits(), credits(&mappings))
                .map_err(show)?;
            assert_eq!(retry.framed_bytes(), framed_bytes);
            assert_eq!(retry.frames_for_test(), frames.as_slice());
        }
        assert_eq!(peer_test_state(&owner)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        assert!(
            owner
                .players
                .iter()
                .all(|resident| resident.native_output.is_none()
                    && resident.loading_reservation.is_none()
                    && resident.v2_loading_permit.is_some())
        );
        assert!(owner.is_frozen());
        assert!(matches!(
            owner.prepare_checkpoint(),
            Err(SharedCheckpointError::Frozen)
        ));
        release_unpublished(&mut owner, &issuer, first)?;
        release_unpublished(&mut owner, &issuer, second)?;
        drop(owner);
        remove_fixture(&root)
    }

    #[test]
    fn actual_guard_budget_credit_mapping_refusals_preserve_heads_and_correction()
    -> Result<(), String> {
        let root = temp_root()?;
        let saved = fixture_for_plan()?;
        let mappings = bindings(&saved, WIRES)?;
        let wrong = bindings(&saved, [301, 302, 303, 304, 305, 306, 307])?;
        let (mut owner, issuer) = SharedAlphaOwner::resume_v2_loading(
            bridge_v2_bundle(&root, saved.clone())?,
            shared_motion_policy(&saved)?,
        )
        .map_err(|_| "resume")?;
        let handle = owner
            .reserve_v2_loading_peer(&issuer, declaration(owner.players[1].identity, 4))
            .map_err(show)?;
        let before = peer_test_state(&owner)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        {
            let mut guard = owner.prepare_v2_loading_guard(&handle).map_err(show)?;
            let pending = correction(&mut guard)?;
            let all_credits = credits(&mappings);
            let (exact_frames, bytes) = {
                let plan = guard
                    .prepare_initial_plan(&mappings, limits(), all_credits)
                    .map_err(show)?;
                (plan.frames_for_test().to_vec(), plan.framed_bytes())
            };
            let mut exact = limits();
            exact.maximum_framed_bytes = bytes;
            {
                let plan = guard
                    .prepare_initial_plan(&mappings, exact, all_credits)
                    .map_err(show)?;
                assert_eq!(plan.frames_for_test(), exact_frames.as_slice());
                assert_eq!(plan.framed_bytes(), bytes);
            }
            let mut short_frames = exact;
            short_frames.maximum_frames = 23;
            assert!(matches!(
                guard.prepare_initial_plan(&mappings, short_frames, all_credits),
                Err(InitialPlanError::BudgetFrames)
            ));
            let mut short_bytes = exact;
            short_bytes.maximum_framed_bytes = bytes.checked_sub(1).ok_or("empty plan")?;
            assert!(matches!(
                guard.prepare_initial_plan(&mappings, short_bytes, all_credits),
                Err(InitialPlanError::BudgetBytes)
            ));
            let mut short_body = exact;
            short_body.maximum_frame_body_bytes = 0;
            assert!(matches!(
                guard.prepare_initial_plan(&mappings, short_body, all_credits),
                Err(InitialPlanError::Frame(_))
            ));
            let exact_work = ProjectionCredits {
                cells: NEIGHBOR_CELLS + CHUNK_CELLS,
                comparisons: NEIGHBOR_COMPARISONS + CHUNK_CELLS * mappings.map().len(),
            };
            {
                let plan = guard
                    .prepare_initial_plan(&mappings, exact, exact_work)
                    .map_err(show)?;
                assert_eq!(plan.frames_for_test(), exact_frames.as_slice());
                assert_eq!(
                    plan.remaining_credits(),
                    ProjectionCredits {
                        cells: 0,
                        comparisons: 0
                    }
                );
            }
            // Refuse both an insufficient neighbor reservation and a center
            // shortfall after reserving neighbor work once, before projection.
            for short in [
                ProjectionCredits {
                    cells: NEIGHBOR_CELLS - 1,
                    comparisons: all_credits.comparisons,
                },
                ProjectionCredits {
                    cells: all_credits.cells,
                    comparisons: NEIGHBOR_COMPARISONS - 1,
                },
                ProjectionCredits {
                    cells: exact_work.cells - 1,
                    comparisons: all_credits.comparisons,
                },
                ProjectionCredits {
                    cells: all_credits.cells,
                    comparisons: exact_work.comparisons - 1,
                },
            ] {
                assert!(matches!(
                    guard.prepare_initial_plan(&mappings, exact, short),
                    Err(InitialPlanError::Chunk(
                        crate::loading_chunk::CandidateChunkError::WorkLimit
                    ))
                ));
            }
            // Neighbor work limits are enforced independently of the shared
            // credits. The one encoded section is reused across eight columns.
            let mut short_cells = exact;
            short_cells.neighbor.maximum_cells = NEIGHBOR_CELLS - 1;
            let mut short_comparisons = exact;
            short_comparisons.neighbor.maximum_comparisons = NEIGHBOR_COMPARISONS - 1;
            for short_limits in [short_cells, short_comparisons] {
                assert!(matches!(
                    guard.prepare_initial_plan(&mappings, short_limits, all_credits),
                    Err(InitialPlanError::Chunk(
                        crate::loading_chunk::CandidateChunkError::WorkLimit
                    ))
                ));
            }
            let mut short_neighbor = exact;
            short_neighbor.neighbor.maximum_output_bytes = 0;
            assert!(matches!(
                guard.prepare_initial_plan(&mappings, short_neighbor, all_credits),
                Err(InitialPlanError::Chunk(
                    crate::loading_chunk::CandidateChunkError::OutputLimit
                ))
            ));
            assert!(matches!(
                guard.prepare_initial_plan(&wrong, exact, all_credits),
                Err(InitialPlanError::Owner(SharedOperationError::Mapping))
            ));
            assert_eq!(correction(&mut guard)?, pending);
            assert_eq!(all_credits, credits(&mappings));
            let retry = guard
                .prepare_initial_plan(&mappings, exact, all_credits)
                .map_err(show)?;
            assert_eq!(retry.frames_for_test(), exact_frames.as_slice());
        }
        assert_eq!(peer_test_state(&owner)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        release_unpublished(&mut owner, &issuer, handle)?;
        drop(owner);
        remove_fixture(&root)
    }

    #[test]
    fn dirty_epoch_guard_accepts_current_stamp_and_refuses_wrong_owner_stale_and_recovery()
    -> Result<(), String> {
        let root = temp_root()?;
        let other_root = temp_root()?;
        let saved = fixture_for_plan()?;
        let mappings = bindings(&saved, WIRES)?;
        let policy = shared_motion_policy(&saved)?;
        let (mut owner, issuer) =
            SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&root, saved.clone())?, policy)
                .map_err(|_| "first resume")?;
        let (mut other, other_issuer) = SharedAlphaOwner::resume_v2_loading(
            bridge_v2_bundle(&other_root, saved.clone())?,
            policy,
        )
        .map_err(|_| "second resume")?;
        let original = owner.committed_epoch().map_err(show)?;
        owner
            .prepare_held_ground_tick_for_test(10)
            .map_err(show)?
            .commit();
        let dirty = owner.committed_epoch().map_err(show)?;
        assert!(dirty.is_dirty());
        assert_eq!(dirty.epoch(), 1);
        assert_eq!(owner.ground.tick(), 10);
        assert_eq!(
            owner
                .retained_v2_record()
                .ok_or("baseline")?
                .record
                .ground
                .tick,
            9
        );
        assert!(owner.validate_committed_epoch(&original).is_err());
        let player = owner.players[1].identity;
        let before = peer_test_state(&owner)?;
        assert!(matches!(
            owner.reserve_v2_loading_peer(&other_issuer, declaration(player, 4)),
            Err(SharedOperationError::WrongOwner)
        ));
        let recovery = declaration(player, 4).with_recovery_wire(
            crate::peer_publication::MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?,
        );
        assert!(matches!(
            owner.reserve_v2_loading_peer(&issuer, recovery),
            Err(SharedOperationError::Mapping)
        ));
        assert_eq!(peer_test_state(&owner)?, before);
        let handle = owner
            .reserve_v2_loading_peer(&issuer, declaration(player, 4))
            .map_err(show)?;
        assert!(matches!(
            other.prepare_v2_loading_guard(&handle),
            Err(SharedOperationError::WrongOwner)
        ));
        let stale = handle.duplicate_for_stale_test();
        {
            let mut guard = owner.prepare_v2_loading_guard(&handle).map_err(show)?;
            assert_eq!(
                guard.facts().map_err(show)?.world(),
                &saved.record.playable.world
            );
            let plan = guard
                .prepare_initial_plan(&mappings, limits(), credits(&mappings))
                .map_err(show)?;
            assert_eq!(plan.frame_count(), 24);
            assert_eq!(decode(&plan.frames_for_test()[4])?.0, 0x49);
        }
        assert!(owner.validate_committed_epoch(&dirty).is_ok());
        release_unpublished(&mut owner, &issuer, handle)?;
        assert!(owner.prepare_v2_loading_guard(&stale).is_err());
        let replacement = owner
            .reserve_v2_loading_peer(&issuer, declaration(player, 5))
            .map_err(show)?;
        assert!(owner.prepare_v2_loading_guard(&stale).is_err());
        {
            let mut guard = owner.prepare_v2_loading_guard(&replacement).map_err(show)?;
            let plan = guard
                .prepare_initial_plan(&mappings, limits(), credits(&mappings))
                .map_err(show)?;
            let join = ironleaf_java::join::decode_join(
                decode(&plan.frames_for_test()[0])?.1,
                ironleaf_java::join::JoinLimits {
                    maximum_payload_bytes: 1024,
                    maximum_dimensions: 4,
                    maximum_identifier_bytes: 128,
                },
            )
            .map_err(show)?;
            assert_eq!(join.fields().player_id, 5);
        }
        assert!(owner.is_frozen() && other.is_frozen());
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        release_unpublished(&mut owner, &issuer, replacement)?;
        drop(owner);
        drop(other);
        // Existing exact fixture cleanup is not a production retirement proof.
        remove_fixture(&root)?;
        remove_fixture(&other_root)
    }
}
