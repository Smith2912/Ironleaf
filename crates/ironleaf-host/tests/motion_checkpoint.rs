//! Original simulated save/restore sequences, without network or native I/O.
use ironleaf_host::{
    motion_checkpoint::{
        MotionCheckpointError, capture_motion, capture_snapshot, restore_motion, retained_motion,
    },
    session_custody::LIMITS,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_locomotion::GroundControls,
    player_motion::{MotionProfile, MotionSnapshot, PlayerMotionState},
};
use ironleaf_storage::{
    actors::{ActorRecord, StoredActor, StoredStack},
    playable::{IdentityEntry, PlayableRecord, decode_playable_record, encode_playable_record},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn profile() -> Result<MotionProfile, String> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)
}
fn floor(p: BlockPos) -> Option<bool> {
    Some(p.y == 0)
}
fn record(owner: &PlayerMotionState) -> PlayableRecord {
    let position = owner.snapshot().position;
    PlayableRecord {
        world_id: [2; 16],
        world: ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries: vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(1))],
        },
        actors: ActorRecord {
            entries: vec![StoredActor {
                slot: 0,
                revision: 7,
                position: BlockPos {
                    x: position[0].floor() as i32,
                    y: position[1].floor() as i32,
                    z: position[2].floor() as i32,
                },
                maximum_stack_count: 8,
                inventory: vec![
                    Some(StoredStack {
                        item: 23,
                        count: 3,
                        wear: None,
                    }),
                    Some(StoredStack {
                        item: 23,
                        count: 5,
                        wear: None,
                    }),
                ],
            }],
        },
        identities: vec![IdentityEntry {
            key: [3; 16],
            slot: 0,
            revision: 7,
        }],
        resources: None,
        motions: vec![capture_motion(0, 7, owner)],
    }
}

#[test]
fn serialized_midair_record_continues_exactly_through_landing_without_losing_items_or_input()
-> Result<(), String> {
    let mut owner = PlayerMotionState::new(profile()?, [0.5, 1.0, 0.5], 0, floor).map_err(show)?;
    owner
        .prepare_controls(
            GroundControls {
                crouching: true,
                sprinting: true,
                jump_requested: true,
            },
            floor,
        )
        .map_err(show)?
        .commit();
    owner
        .prepare_step(1, [0.0; 2], 256, floor)
        .map_err(show)?
        .commit();
    owner
        .prepare_step(2, [0.0; 2], 256, floor)
        .map_err(show)?
        .commit();
    let original = record(&owner);
    assert_eq!(original.motions[0].flags, 0x1e);
    let bytes = encode_playable_record(&original, LIMITS).map_err(show)?;
    assert_eq!(bytes[4], 4);
    let decoded = decode_playable_record(&bytes, LIMITS).map_err(show)?;
    assert_eq!(decoded, original);
    let mut resumed = restore_motion(&decoded, LIMITS, 0, profile()?, 100, floor)
        .map_err(show)?
        .ok_or("missing saved motion")?;
    assert_eq!(resumed.snapshot(), owner.snapshot());
    for offset in 1..=10 {
        let expected = owner
            .prepare_step(2 + offset, [0.0; 2], 256, floor)
            .map_err(show)?
            .commit();
        let actual = resumed
            .prepare_step(100 + offset, [0.0; 2], 256, floor)
            .map_err(show)?
            .commit();
        assert_eq!(actual.snapshot, expected.snapshot);
        assert_eq!(actual.jumped, expected.jumped);
        // The initial jump is tick1: inclusive ten-step delay permits the next
        // held jump at11 (offset9), identically after EACH checkpoint roundtrip.
        assert_eq!(actual.jumped, offset == 9);
        // Every intermediate phase can be serialized and restored, including
        // apex, descent and landing, with the same actor and inventory custody.
        let next_record = record(&resumed);
        assert_eq!(
            next_record.actors.entries[0].inventory,
            original.actors.entries[0].inventory
        );
        assert_eq!(next_record.identities, original.identities);
        assert_eq!(next_record.world, original.world);
        let next_bytes = encode_playable_record(&next_record, LIMITS).map_err(show)?;
        let next = decode_playable_record(&next_bytes, LIMITS).map_err(show)?;
        resumed = restore_motion(&next, LIMITS, 0, profile()?, 100 + offset, floor)
            .map_err(show)?
            .ok_or("missing intermediate motion")?;
    }
    assert!(!resumed.snapshot().grounded);
    assert_eq!(resumed.snapshot().position[1], 1.875);
    assert_eq!(resumed.snapshot().vertical_velocity, 0.25);
    assert_eq!(resumed.snapshot().jump_delay, 9);
    Ok(())
}

#[test]
fn absent_or_malformed_associations_do_not_query_world_or_invent_motion() -> Result<(), String> {
    let owner = PlayerMotionState::new(profile()?, [0.5, 1.0, 0.5], 0, floor).map_err(show)?;
    let mut saved = record(&owner);
    for bad in 0..4 {
        let mut invalid = saved.clone();
        match bad {
            0 => invalid.motions[0].revision += 1,
            1 => invalid.motions[0].flags |= 0x80,
            2 => invalid.motions[0].position_bits[0] = 10.5f64.to_bits(),
            _ => invalid.identities[0].revision += 1,
        }
        let before = invalid.clone();
        let mut queries = 0;
        assert!(matches!(
            restore_motion(&invalid, LIMITS, 0, profile()?, 0, |p| {
                queries += 1;
                floor(p)
            }),
            Err(MotionCheckpointError::Record(_))
        ));
        assert_eq!(queries, 0);
        assert_eq!(invalid, before);
    }
    saved.motions.clear();
    let bytes = encode_playable_record(&saved, LIMITS).map_err(show)?;
    assert_eq!(bytes[4], 1);
    let mut queries = 0;
    assert!(
        restore_motion(&saved, LIMITS, 0, profile()?, 0, |p| {
            queries += 1;
            floor(p)
        })
        .map_err(show)?
        .is_none()
    );
    assert_eq!(queries, 0);
    Ok(())
}

#[test]
fn signed_zero_and_distinct_current_previous_jump_flags_roundtrip_exactly() -> Result<(), String> {
    for (held, requested, sprinting, expected_flags) in
        [(true, false, false, 0x06), (false, true, true, 0x1c)]
    {
        let snapshot = MotionSnapshot {
            position: [-0.0, 3.0, 0.5],
            vertical_velocity: -0.0,
            grounded: false,
            jump_held: held,
            jump_delay: 0,
            controls: GroundControls {
                crouching: true,
                sprinting,
                jump_requested: requested,
            },
        };
        let owner = PlayerMotionState::restore(profile()?, snapshot, 9, floor).map_err(show)?;
        let saved = record(&owner);
        assert_eq!(saved.motions[0].flags, expected_flags);
        assert_eq!(saved.motions[0].position_bits[0], (-0.0f64).to_bits());
        assert_eq!(saved.motions[0].vertical_velocity_bits, (-0.0f64).to_bits());
        let bytes = encode_playable_record(&saved, LIMITS).map_err(show)?;
        let decoded = decode_playable_record(&bytes, LIMITS).map_err(show)?;
        let resumed = restore_motion(&decoded, LIMITS, 0, profile()?, 0, floor)
            .map_err(show)?
            .ok_or("missing zero-bit snapshot")?;
        assert_eq!(capture_motion(0, 7, &resumed), saved.motions[0]);
    }
    Ok(())
}

#[test]
fn failed_geometry_and_discarded_step_keep_saved_bits_and_tick() -> Result<(), String> {
    let mut owner = PlayerMotionState::new(profile()?, [0.5, 1.0, 0.5], 0, floor).map_err(show)?;
    let saved = record(&owner);
    let before = encode_playable_record(&saved, LIMITS).map_err(show)?;
    for unknown in [false, true] {
        assert!(matches!(
            restore_motion(&saved, LIMITS, 0, profile()?, 0, |_| {
                if unknown { None } else { Some(false) }
            }),
            Err(MotionCheckpointError::Motion(_))
        ));
        assert_eq!(
            encode_playable_record(&saved, LIMITS).map_err(show)?,
            before
        );
    }
    let staged = owner
        .prepare_step(1, [0.1, 0.0], 256, floor)
        .map_err(show)?;
    drop(staged); // Host output reservation/revision revalidation failed.
    assert_eq!(owner.tick(), 0);
    assert_eq!(record(&owner), saved);
    Ok(())
}

#[test]
fn retained_snapshot_is_exact_custody_without_profile_or_geometry_assertion() -> Result<(), String>
{
    // No world callback or profile is needed to retain valid encoded custody.
    // This grounded snapshot has no supporting block at its position in the saved
    // world. Custody accepts its bits; geometry validation remains a separate gate.
    let owner = PlayerMotionState::new(profile()?, [0.5, 1.0, 0.5], 0, floor).map_err(show)?;
    let mut saved = record(&owner);
    let snapshot = MotionSnapshot {
        position: [-0.0, 3.0, 0.5],
        vertical_velocity: -0.0,
        grounded: true,
        jump_held: false,
        jump_delay: 0,
        controls: GroundControls {
            crouching: true,
            sprinting: false,
            jump_requested: true,
        },
    };
    saved.actors.entries[0].position = BlockPos { x: 0, y: 3, z: 0 };
    saved.motions[0] = capture_snapshot(0, 7, snapshot);
    let before = saved.clone();
    let retained = retained_motion(&saved, LIMITS, 0)
        .map_err(show)?
        .ok_or("missing retained snapshot")?;
    assert_eq!(capture_snapshot(0, 7, retained), saved.motions[0]);
    assert_eq!(saved, before);
    assert!(retained_motion(&saved, LIMITS, 1).map_err(show)?.is_none());
    assert!(matches!(
        restore_motion(&saved, LIMITS, 0, profile()?, 0, floor),
        Err(MotionCheckpointError::Motion(_))
    ));
    // Whole-record validation is required even when the requested slot is absent.
    let mut invalid = saved.clone();
    invalid.motions[0].flags |= 0x80;
    assert!(matches!(
        retained_motion(&invalid, LIMITS, 1),
        Err(MotionCheckpointError::Record(_))
    ));
    assert_eq!(saved, before);
    Ok(())
}

#[test]
fn legacy_controls_only_release_then_repress_cannot_refill_jump_before_a_tick() -> Result<(), String>
{
    let snapshot = MotionSnapshot {
        position: [0.5, 1.0, 0.5],
        vertical_velocity: 0.0,
        grounded: true,
        jump_held: true,
        jump_delay: 7,
        controls: GroundControls::default(),
    };
    let mut continuous =
        PlayerMotionState::restore(profile()?, snapshot, 0, floor).map_err(show)?;
    let original = record(&continuous);
    let mut legacy = encode_playable_record(&original, LIMITS).map_err(show)?;
    assert_eq!(legacy[4], 4);
    assert_eq!(legacy.pop(), Some(7)); // Exactly one appended cooldown byte.
    legacy[4] = 2;
    let decoded = decode_playable_record(&legacy, LIMITS).map_err(show)?;
    assert_eq!(decoded.actors, original.actors);
    assert_eq!(decoded.identities, original.identities);
    assert_eq!(decoded.world, original.world);
    let saved = retained_motion(&decoded, LIMITS, 0)
        .map_err(show)?
        .ok_or("motion")?;
    assert!(saved.jump_held);
    assert!(!saved.controls.jump_requested);
    assert_eq!(saved.jump_delay, 10);
    let mut resumed = restore_motion(&decoded, LIMITS, 0, profile()?, 100, floor)
        .map_err(show)?
        .ok_or("restored")?;
    let held = GroundControls {
        jump_requested: true,
        ..GroundControls::default()
    };
    continuous
        .prepare_controls(held, floor)
        .map_err(show)?
        .commit();
    for _ in 0..20 {
        resumed
            .prepare_controls(held, floor)
            .map_err(show)?
            .commit();
    }
    assert_eq!(resumed.snapshot().jump_delay, 10);
    assert_eq!(resumed.tick(), 100);
    assert!(
        !continuous
            .prepare_step(1, [0.0; 2], 256, floor)
            .map_err(show)?
            .commit()
            .jumped
    );
    assert!(
        !resumed
            .prepare_step(101, [0.0; 2], 256, floor)
            .map_err(show)?
            .commit()
            .jumped
    );
    // An actual released step resets both eligibility states, so conservative
    // migration cannot permanently suppress a later legitimate jump.
    continuous
        .prepare_controls(GroundControls::default(), floor)
        .map_err(show)?
        .commit();
    resumed
        .prepare_controls(GroundControls::default(), floor)
        .map_err(show)?
        .commit();
    continuous
        .prepare_step(2, [0.0; 2], 256, floor)
        .map_err(show)?
        .commit();
    resumed
        .prepare_step(102, [0.0; 2], 256, floor)
        .map_err(show)?
        .commit();
    continuous
        .prepare_controls(held, floor)
        .map_err(show)?
        .commit();
    resumed
        .prepare_controls(held, floor)
        .map_err(show)?
        .commit();
    let a = continuous
        .prepare_step(3, [0.0; 2], 256, floor)
        .map_err(show)?
        .commit();
    let b = resumed
        .prepare_step(103, [0.0; 2], 256, floor)
        .map_err(show)?
        .commit();
    assert!(a.jumped && b.jumped);
    assert_eq!(a.snapshot, b.snapshot);
    Ok(())
}
