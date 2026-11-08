// Include in shared_alpha_owner's existing Unix actual-store fixture module.
// Model/encoded-frame evidence only; no native IDs, delivery or authentication.
mod v2_recovery_tests {
    use super::*;
    use crate::peer_publication::MenuWireDeclaration;
    use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};

    const WIRES: [i32; 7] = [201, 202, 203, 204, 205, 206, 207];
    fn show(error: impl core::fmt::Debug) -> String {
        format!("{error:?}")
    }
    fn declaration(
        player: HostPlayerKey,
        bytes: usize,
    ) -> Result<SharedResidentDeclaration, String> {
        Ok(SharedResidentDeclaration::new(
            player,
            3,
            WIRES,
            InventoryLimits {
                maximum_payload_bytes: bytes,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .with_recovery_wire(MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?))
    }

    #[test]
    fn actual_recovery_constructor_refusals_preserve_resumed_custody() -> Result<(), String> {
        let root = temp_root()?;
        let saved = bridge_v2_fixture();
        let (mut owner, issuer) = SharedAlphaOwner::resume_v2_loading(
            bridge_v2_bundle(&root, saved.clone())?,
            shared_motion_policy(&saved)?,
        )
        .map_err(|_| "resume")?;
        let before = owner.snapshot().map_err(show)?;
        let generation = owner.association_generation;
        let player = owner.players[0].identity;
        let missing = SharedResidentDeclaration::new(
            player,
            3,
            WIRES,
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        );
        assert!(matches!(
            owner.reserve_v2_loading_peer_borrowed(&issuer, &missing),
            Err(SharedOperationError::Mapping)
        ));
        let too_small = declaration(player, 1)?;
        assert!(
            owner
                .reserve_v2_loading_peer_borrowed(&issuer, &too_small)
                .is_err()
        );
        // A different resident cannot acquire the retained table's menu.
        let wrong = declaration(owner.players[1].identity, 512)?;
        assert!(matches!(
            owner.reserve_v2_loading_peer_borrowed(&issuer, &wrong),
            Err(SharedOperationError::Mapping)
        ));
        assert_eq!(owner.association_generation, generation);
        assert!(
            owner.players.iter().all(|p| p.peer.is_none()
                && p.association.is_none()
                && p.v2_loading_permit.is_none())
        );
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        drop(owner);
        remove_fixture(&root)
    }

    #[cfg(feature = "shared-snapshot-renderer")]
    #[test]
    fn actual_recovery_guard_has_three_exact_heads_and_twenty_five_frames() -> Result<(), String> {
        use crate::{
            loading_chunk::{
                CHUNK_CELLS, CandidateChunkLimits, FINITE_CHUNK_COMPARISONS,
                FiniteCandidateChunkLimits,
            },
            section_projection::{ProjectionCredits, StateMapping},
            shared_initial_plan::InitialPlanLimits,
            survival_projection::FiniteSurvivalBindings,
        };
        use ironleaf_java::core_profile::CandidateCoreProfile;
        let root = temp_root()?;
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
        // Preserve the actual table, cursor and worn tool in this stored root.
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
        let policy = shared_motion_policy(&saved)?;
        let bindings = FiniteSurvivalBindings::new(policy.profile(), WIRES, &maps).map_err(show)?;
        let (mut owner, issuer) =
            SharedAlphaOwner::resume_v2_loading(bridge_v2_bundle(&root, saved.clone())?, policy)
                .map_err(|_| "resume")?;
        let handle = owner
            .reserve_v2_loading_peer(&issuer, declaration(owner.players[0].identity, 512)?)
            .map_err(show)?;
        let before = owner.snapshot().map_err(show)?;
        let heads = owner.players[0]
            .peer
            .as_ref()
            .ok_or("peer")?
            .initial_loading_packets()
            .ok_or("initial heads")?;
        assert_eq!(heads.len(), 3);
        let screen = ironleaf_java::menu_lifecycle::decode_open_screen(
            heads.as_slice()[0].bytes(),
            ironleaf_java::menu_lifecycle::MenuLifecycleLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(show)?;
        let content = ironleaf_java::gameplay_inventory::decode_container_content(
            heads.as_slice()[1].bytes(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(show)?;
        assert_eq!(content.container_id, screen.container_id);
        assert_eq!(content.content.state_id, 1);
        assert_eq!(
            content.content.slots[1].map(|s| (s.item_id, s.count)),
            Some((202, 2))
        );
        assert_eq!(
            content.content.carried.map(|s| (s.item_id, s.count)),
            Some((203, 2))
        );
        let worn = content.content.slots[37].ok_or("projected tool")?;
        assert_eq!((worn.item_id, worn.count), (206, 1));
        assert_eq!(worn.damage, Some(1));
        let limits = InitialPlanLimits {
            maximum_frames: 25,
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
                maximum_cells: 4160,
                maximum_comparisons: 1_049_088,
            },
        };
        let credits = ProjectionCredits {
            cells: 4160 + CHUNK_CELLS + 7,
            comparisons: 1_049_088 + CHUNK_CELLS * bindings.map().len() + 13,
        };
        {
            let mut guard = owner.prepare_v2_loading_guard(&handle).map_err(show)?;
            assert_eq!(guard.packet_count(), 3);
            let frames = {
                let plan = guard
                    .prepare_initial_plan(&bindings, limits, credits)
                    .map_err(show)?;
                assert_eq!(plan.frame_count(), 25);
                plan.frames_for_test().to_vec()
            };
            let ids = [
                0x32, 0x0a, 0x41, 0x6b, 0x49, 0x2c, 0x73, 0x63, 0x27, 0x82, 0x83, 0x60, 0x7e, 0x12,
                0x0c, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x0b,
            ];
            for (index, (frame, expected)) in frames.iter().zip(ids).enumerate() {
                let decoded = ironleaf_wire::frame::decode_uncompressed(
                    frame,
                    ironleaf_wire::frame::FrameLimits {
                        maximum_body_bytes: 131_077,
                        maximum_length_prefix_bytes: 5,
                    },
                )
                .map_err(show)?
                .ok_or("incomplete frame")?;
                assert_eq!(decoded.id, expected);
                assert_eq!(decoded.consumed, frame.len());
                if let Some(head) = match index {
                    3 => Some(2),
                    12 => Some(0),
                    13 => Some(1),
                    _ => None,
                } {
                    assert_eq!(decoded.payload, heads.as_slice()[head].bytes());
                }
            }
            let mut short = limits;
            short.maximum_frames = 24;
            assert!(
                guard
                    .prepare_initial_plan(&bindings, short, credits)
                    .is_err()
            );
            let retry = guard
                .prepare_initial_plan(&bindings, limits, credits)
                .map_err(show)?;
            assert_eq!(retry.frames_for_test(), frames.as_slice());
        }
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert_eq!(owner.retained_v2_record(), Some(&saved));
        let mut custody = Some(handle);
        owner
            .rollback_v2_loading_peer(&issuer, &mut custody)
            .map_err(show)?;
        assert!(custody.is_none());
        drop(owner);
        remove_fixture(&root)
    }
}
