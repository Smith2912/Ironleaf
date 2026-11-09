//! Synthetic original pending-owner tests; no receipt, auth or Ready is minted.
use super::*;
use ironleaf_sim::{ground_locomotion::GroundControls, player_motion::MotionSnapshot};
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn motion() -> MotionStamp {
    MotionStamp {
        tick: 9,
        snapshot: MotionSnapshot {
            position: [0.5, 1.0, 0.5],
            vertical_velocity: 0.0,
            grounded: true,
            jump_held: false,
            jump_delay: 0,
            controls: GroundControls::default(),
        },
    }
}
#[test]
fn actual_pending_ack_refusals_and_drop_preserve_exact_owned_stamp() -> Result<(), String> {
    let stamp = motion();
    let mut owner = TeleportPending::new();
    let pending = owner
        .stage_motion_new(stamp, [10.0, 20.0], 7, 3)
        .map_err(show)?
        .commit();
    let value = TeleportAccept {
        id: pending.id(),
        position: stamp.snapshot.position,
        yaw: 0.0,
        pitch: 0.0,
    };
    for (value, actor, world, actual, expected) in [
        (
            TeleportAccept {
                id: value.id + 1,
                ..value
            },
            7,
            3,
            stamp,
            TeleportPendingError::IdMismatch,
        ),
        (value, 8, 3, stamp, TeleportPendingError::RevisionMismatch),
        (value, 7, 4, stamp, TeleportPendingError::RevisionMismatch),
        (
            value,
            7,
            3,
            MotionStamp { tick: 10, ..stamp },
            TeleportPendingError::MotionMismatch,
        ),
        (
            TeleportAccept {
                yaw: f32::NAN,
                ..value
            },
            7,
            3,
            stamp,
            TeleportPendingError::InvalidRotation,
        ),
        (
            TeleportAccept {
                id: value.id + 1,
                position: [90.0, 40.0, 80.0],
                ..value
            },
            7,
            3,
            stamp,
            TeleportPendingError::IdMismatch,
        ),
        (
            TeleportAccept {
                position: [90.0, 40.0, 80.0],
                ..value
            },
            7,
            3,
            stamp,
            TeleportPendingError::InvalidPosition,
        ),
        (
            TeleportAccept {
                position: [f64::NAN, 1.0, 0.0],
                ..value
            },
            7,
            3,
            stamp,
            TeleportPendingError::InvalidPosition,
        ),
    ] {
        assert_eq!(
            stage_shared_initial_ack(&mut owner, value, actor, world, actual).err(),
            Some(expected)
        );
        assert_eq!(owner.pending(), Some(pending));
        assert_eq!(owner.last_id(), pending.id());
    }
    {
        let staged = stage_shared_initial_ack(&mut owner, value, 7, 3, stamp).map_err(show)?;
        // Client coordinates do not become authoritative owned motion.
        assert_eq!(staged.pending().position(), stamp.snapshot.position);
        assert_eq!(staged.pending().motion_stamp(), Some(stamp));
    }
    assert_eq!(owner.pending(), Some(pending));
    assert_eq!(
        stage_shared_initial_ack(&mut owner, value, 7, 3, stamp)
            .map_err(show)?
            .commit(),
        pending
    );
    assert!(owner.pending().is_none());
    assert_eq!(owner.last_id(), pending.id());
    assert_eq!(
        stage_shared_initial_ack(&mut owner, value, 7, 3, stamp).err(),
        Some(TeleportPendingError::MissingPending)
    );
    Ok(())
}

#[test]
fn actual_busy_shared_queue_preserves_staged_ground_and_observer_pending() -> Result<(), String> {
    use ironleaf_model::{BlockPos, BlockState};
    use ironleaf_sim::{
        ground_items::GroundItems,
        inventory::{Inventory, ItemId},
    };
    let profile = SurvivalProfile {
        binding: [1; 16],
        items: [1, 2, 3, 4, 5, 6, 7],
        states: [0, 1, 2, 3, 4, 5].map(BlockState),
        tool_durability: [11, 19],
        stack_limit: 64,
        protected: Vec::new(),
    };
    let projection =
        SharedPeerProfile::new(&profile, [101, 102, 103, 104, 105, 106, 107]).map_err(show)?;
    let inventory = Inventory::new(41, 41, 64).map_err(show)?;
    let mut peer = SharedPeerProtocol::new_declared(
        projection,
        1,
        3,
        &inventory,
        None,
        ironleaf_java::gameplay_inventory::InventoryLimits {
            maximum_payload_bytes: 512,
        },
        ironleaf_java::gameplay::GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    // The real initial queue is still held. No fabricated drain/receipt/Ready.
    let heads = peer.initial_loading_packets().ok_or("initial heads")?;
    let mut ground = GroundItems::new(4, 64).map_err(show)?;
    let before = ground.try_snapshot().map_err(show)?;
    let stamp = motion();
    let mut pending = TeleportPending::new();
    let old = pending
        .stage_motion_new(stamp, [0.0; 2], 7, 3)
        .map_err(show)?
        .commit();
    {
        let spawn = ground
            .prepare_spawn(
                0,
                BlockPos { x: 0, y: 1, z: 0 },
                Stack::new(ItemId(5), 1).map_err(show)?,
                40,
            )
            .map_err(show)?;
        let item = match spawn.change() {
            ironleaf_sim::ground_items::GroundChange::Spawned(item) => item,
            _ => return Err("wrong ground change".into()),
        };
        let correction = stage_world_correction(&mut pending, stamp, 7, 4)
            .map_err(show)?
            .ok_or("replacement")?;
        assert!(
            peer.prepare_shared_harvest(
                1,
                crate::peer_publication::BlockProjection {
                    packed_position: 0,
                    state_id: 0,
                },
                None,
                Some(item),
                Some(correction_projection(&correction))
            )
            .is_err()
        );
        // Both actual preparation guards drop; nothing was committed or sent.
    }
    assert_eq!(ground.try_snapshot().map_err(show)?, before);
    assert_eq!(ground.total_count(), 0);
    assert_eq!(pending.pending(), Some(old));
    assert_eq!(pending.last_id(), old.id());
    let after = peer.initial_loading_packets().ok_or("heads lost")?;
    assert_eq!(heads.len(), after.len());
    for (left, right) in heads.as_slice().iter().zip(after.as_slice()) {
        assert_eq!(left.id(), right.id());
        assert_eq!(left.bytes(), right.bytes());
    }
    Ok(())
}

// Actual model producer fixtures only. Logical/model receipt simulation is not
// physical write completion, authentication, a client result or native parity.
#[cfg(all(unix, feature = "shared-snapshot-renderer"))]
mod actual_model {
    use super::super::super::bundle_integration_tests::{
        model_play_fixture, model_play_fixture_collectible,
    };
    use super::*;
    fn drain(
        owner: &mut SharedAlphaOwner,
        permit: &mut SharedResidentPermit,
    ) -> Result<(), String> {
        for _ in 0..8 {
            if owner.pop_output(permit).map_err(show)?.is_none() {
                return Ok(());
            }
        }
        assert!(owner.pop_output(permit).map_err(show)?.is_none());
        Ok(())
    }
    fn step(owner: &mut SharedAlphaOwner, permits: &[&SharedResidentPermit]) -> Result<(), String> {
        let mut committed = Some(
            owner
                .prepare_v2_group_motion(permits, [SharedGroupMotionInput::default(); 2])
                .map_err(show)?
                .prepare_outputs([None; 2])
                .map_err(show)?
                .commit(),
        );
        owner.finish_v2_group_motion(&mut committed).map_err(show)?;
        assert!(committed.is_none());
        Ok(())
    }
    #[test]
    fn actual_ready_one_held_one_group_preparation_drop_is_atomic() -> Result<(), String> {
        let (_root, mut owner, permits, _) = model_play_fixture(1)?;
        let permit = permits[0].as_ref().ok_or("actual ready permit")?;
        let before = owner.snapshot().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        {
            let staged = owner
                .prepare_v2_group_motion(&[permit], [SharedGroupMotionInput::default(); 2])
                .map_err(show)?;
            assert!(staged.reports()[0].is_some());
            assert!(staged.reports()[1].is_none());
            let _publication = staged.prepare_outputs([None; 2]).map_err(show)?;
        }
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        step(&mut owner, &[permit])?;
        assert_eq!(owner.ground.tick(), before.ground.tick + 1);
        assert_eq!(owner.snapshot().map_err(show)?.ledger, before.ledger);
        assert_eq!(
            owner.v2_motion.as_ref().ok_or("motion")?.residents[1]
                .as_ref()
                .ok_or("held")?
                .motion
                .tick(),
            before.ground.tick
        );
        assert!(owner.committed_epoch().map_err(show)?.is_dirty());
        // Fixture markers are retained; dropping is not retirement evidence.
        Ok(())
    }
    #[test]
    fn actual_world_effect_queue_refusal_and_pending_observer_replacement_conserve()
    -> Result<(), String> {
        let (_root, mut owner, mut permits, bindings) = model_play_fixture(2)?;
        let (first, second) = permits.split_at_mut(1);
        let player = first[0].as_mut().ok_or("first actual permit")?;
        let observer = second[0].as_mut().ok_or("second actual permit")?;
        let complete = owner.committed_epoch().map_err(show)?;
        assert!(
            owner
                .prepare_v2_group_motion(&[&*observer], [SharedGroupMotionInput::default(); 2])
                .is_err()
        );
        assert!(owner.validate_committed_epoch(&complete).is_ok());
        let mut committed = Some(
            owner
                .prepare_v2_group_motion(
                    &[&*player, &*observer],
                    [SharedGroupMotionInput::default(); 2],
                )
                .map_err(show)?
                .prepare_outputs([None, Some([0.0; 2])])
                .map_err(show)?
                .commit(),
        );
        owner.finish_v2_group_motion(&mut committed).map_err(show)?;
        let old = owner.players[1]
            .v2_loading_permit
            .as_ref()
            .ok_or("pending owner")?
            .correction()
            .pending()
            .ok_or("actual correction")?;
        owner.apply_v2_selection(player, 1).map_err(show)?;
        let request = UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(1, 0, 0).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        };
        let before = owner.snapshot().map_err(show)?;
        let epoch = owner.committed_epoch().map_err(show)?;
        assert!(
            owner
                .apply_v2_placement(player, &[&*observer], request, &bindings)
                .is_err()
        );
        assert_eq!(owner.snapshot().map_err(show)?, before);
        assert!(owner.validate_committed_epoch(&epoch).is_ok());
        assert_eq!(
            owner.players[1]
                .v2_loading_permit
                .as_ref()
                .ok_or("pending")?
                .correction()
                .pending(),
            Some(old)
        );
        drain(&mut owner, player)?;
        drain(&mut owner, observer)?;
        owner
            .apply_v2_placement(player, &[&*observer], request, &bindings)
            .map_err(show)?;
        let after = owner.snapshot().map_err(show)?;
        assert_eq!(after.ledger.source, before.ledger.source);
        assert_eq!(after.ledger.destroyed, before.ledger.destroyed);
        assert_eq!(after.ledger.tools, before.ledger.tools);
        assert_eq!(
            owner
                .world
                .block(ironleaf_model::BlockPos { x: 1, y: 1, z: 0 })
                .map_err(show)?,
            owner.profile.states[4]
        );
        let replacement = owner.players[1]
            .v2_loading_permit
            .as_ref()
            .ok_or("pending")?
            .correction()
            .pending()
            .ok_or("replacement")?;
        assert_eq!(replacement.id(), old.id() + 1);
        assert_eq!(replacement.world_revision(), owner.world.revision());
        let ack = TeleportAccept {
            id: old.id(),
            position: old.position(),
            yaw: 0.0,
            pitch: 0.0,
        };
        assert!(owner.accept_v2_play_correction(observer, ack).is_err());
        assert_eq!(
            owner.players[1]
                .v2_loading_permit
                .as_ref()
                .ok_or("pending")?
                .correction()
                .pending(),
            Some(replacement)
        );
        drain(&mut owner, player)?;
        drain(&mut owner, observer)?;
        owner
            .accept_v2_play_correction(
                observer,
                TeleportAccept {
                    id: replacement.id(),
                    position: replacement.position(),
                    ..ack
                },
            )
            .map_err(show)?;
        assert!(
            owner.players[1]
                .v2_loading_permit
                .as_ref()
                .ok_or("pending")?
                .correction()
                .pending()
                .is_none()
        );
        Ok(())
    }
    #[test]
    fn actual_two_ready_pending_finish_completes_only_at_earned_tick_and_keeps_mass()
    -> Result<(), String> {
        for collectible in [true, false] {
            let (_root, mut owner, mut permits, bindings) =
                model_play_fixture_collectible(2, collectible)?;
            let (first, second) = permits.split_at_mut(1);
            let player = first[0].as_mut().ok_or("first actual permit")?;
            let observer = second[0].as_mut().ok_or("second actual permit")?;
            let before = owner.snapshot().map_err(show)?;
            let request = PlayerAction {
                action: 0,
                packed_position: ironleaf_java::packed_position::pack(1, 0, 0).map_err(show)?,
                face: 1,
                sequence: 1,
            };
            assert_eq!(
                owner
                    .apply_v2_dig(player, &[&*observer], request, &bindings)
                    .map_err(show)?,
                SharedDigOutcome::Started
            );
            assert_eq!(
                owner
                    .apply_v2_dig(
                        player,
                        &[&*observer],
                        PlayerAction {
                            action: 3,
                            sequence: 2,
                            ..request
                        },
                        &bindings
                    )
                    .map_err(show)?,
                SharedDigOutcome::Pending
            );
            assert!(
                owner
                    .service_v2_pending_harvest(player, &[&*observer], &bindings)
                    .map_err(show)?
                    .is_none()
            );
            for _ in 0..3 {
                step(&mut owner, &[&*player, &*observer])?;
                drain(&mut owner, player)?;
                drain(&mut owner, observer)?;
            }
            assert_eq!(
                owner
                    .service_v2_pending_harvest(player, &[&*observer], &bindings)
                    .map_err(show)?,
                Some(SharedDigOutcome::Harvested)
            );
            let after = owner.snapshot().map_err(show)?;
            assert_eq!(after.ledger.source, before.ledger.source);
            if collectible {
                assert_eq!(after.ledger.destroyed, before.ledger.destroyed);
            } else {
                assert_eq!(after.ledger.destroyed.wood, before.ledger.destroyed.wood);
                assert_eq!(
                    after.ledger.destroyed.stone,
                    before.ledger.destroyed.stone + 1
                );
            }
            assert_eq!(after.ledger.tools, before.ledger.tools);
            assert_eq!(owner.ground.total_count(), u64::from(collectible));
            assert_eq!(
                owner
                    .world
                    .block(ironleaf_model::BlockPos { x: 1, y: 0, z: 0 })
                    .map_err(show)?,
                owner.profile.states[0]
            );
            if collectible {
                assert!(owner.ground.items()[0].available_at > owner.ground.tick());
            } else {
                assert!(owner.ground.items().is_empty());
            }
            assert!(
                owner
                    .apply_v2_dig(player, &[&*observer], request, &bindings)
                    .is_err()
            );
            assert_eq!(owner.ground.total_count(), u64::from(collectible));
        }
        Ok(())
    }
}
