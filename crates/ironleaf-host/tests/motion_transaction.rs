//! Actual original owner/codec composition with simulated output reservation.
//! No Minecraft client, native write, listener or authentication is executed.
use ironleaf_host::{
    motion_transaction::{MotionTransactionError, prepare_correction_step, prepare_motion_ack},
    slice::SliceHost,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    teleport_pending::{MotionStamp, TeleportPending, TeleportPendingError},
};
use ironleaf_java::teleport::{
    TeleportAccept, TeleportLimits, decode_accept, decode_correction, encode_accept,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_locomotion::GroundControls,
    inventory::{Inventory, ItemId, Stack},
    player_motion::MotionProfile,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn fixture() -> Result<SliceHost, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        1024,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(1, 1, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let mut host = SliceHost::new(
        (
            editor,
            ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
        ),
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: 0,
            maximum_y: 8,
        },
        BlockState(9),
        ItemId(23),
    )
    .map_err(show)?;
    host.enable_motion(MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?)
        .map_err(show)?;
    host.prepare_motion_controls(GroundControls {
        jump_requested: true,
        ..GroundControls::default()
    })
    .map_err(show)?
    .commit();
    Ok(host)
}

#[test]
fn failed_output_reservation_and_invalid_rotation_preserve_every_staged_owner() -> Result<(), String>
{
    let mut host = fixture()?;
    let mut pending = TeleportPending::new();
    let before = host.motion_snapshot();
    let ar = host.actor().map_err(show)?.revision;
    for _ in 0..3 {
        let prepared =
            prepare_correction_step(&mut host, &mut pending, 1, [0.1, 0.0], [20.0, 30.0])
                .map_err(show)?;
        assert!(prepared.preview().motion.jumped);
        let decoded = decode_correction(
            prepared.packet().as_bytes(),
            TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        assert_eq!(decoded.state.delta, [0.0, 0.375, 0.0]);
        drop(prepared); // No output reservation was granted.
        assert_eq!(host.motion_snapshot(), before);
        assert_eq!(host.motion_tick(), Some(0));
        assert_eq!(host.actor().map_err(show)?.revision, ar);
        assert_eq!(host.position(), [8.0, 1.0, 8.0]);
        assert_eq!(pending.pending(), None);
        assert_eq!(pending.last_id(), 0);
    }
    assert!(matches!(
        prepare_correction_step(&mut host, &mut pending, 1, [0.0; 2], [f32::NAN, 0.0]),
        Err(MotionTransactionError::Pending(
            TeleportPendingError::InvalidRotation
        ))
    ));
    assert_eq!(host.motion_snapshot(), before);
    assert_eq!(pending.pending(), None);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(8)
    );
    Ok(())
}

#[test]
fn crossing_actor_cell_binds_correction_to_the_committed_revision() -> Result<(), String> {
    let mut host = fixture()?;
    let mut pending = TeleportPending::new();
    for tick in 1..=2 {
        let ar = host.actor().map_err(show)?.revision;
        host.prepare_motion_step(ar, 0, tick, [0.0; 2], 256)
            .map_err(show)?
            .commit();
    }
    let before = host.motion_snapshot();
    let ar = host.actor().map_err(show)?.revision;
    let staged =
        prepare_correction_step(&mut host, &mut pending, 3, [0.0; 2], [0.0; 2]).map_err(show)?;
    assert_eq!(staged.preview().actor_revision, ar + 1);
    assert_eq!(staged.preview().motion.snapshot.position[1], 2.125);
    drop(staged);
    assert_eq!(host.actor().map_err(show)?.revision, ar);
    assert_eq!(host.motion_snapshot(), before);
    assert_eq!(pending.pending(), None);
    let (packet, report) = prepare_correction_step(&mut host, &mut pending, 3, [0.0; 2], [0.0; 2])
        .map_err(show)?
        .commit();
    let decoded = decode_correction(
        packet.as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(host.actor().map_err(show)?.position.y, 2);
    assert_eq!(host.actor().map_err(show)?.revision, ar + 1);
    let stamp = MotionStamp {
        snapshot: report.motion.snapshot,
        tick: 3,
    };
    let retained = pending.pending();
    assert_eq!(
        pending.stage_motion_ack(decoded.id, ar, 0, stamp).err(),
        Some(TeleportPendingError::RevisionMismatch)
    );
    assert_eq!(pending.pending(), retained);
    pending
        .stage_motion_ack(decoded.id, ar + 1, 0, stamp)
        .map_err(show)?
        .commit();
    assert_eq!(host.motion_snapshot(), Some(stamp.snapshot));
    assert_eq!(host.motion_tick(), Some(3));
    Ok(())
}

#[test]
fn encoded_correction_matching_ack_and_next_tick_preserve_velocity_and_consumed_jump()
-> Result<(), String> {
    let mut host = fixture()?;
    let mut pending = TeleportPending::new();
    let prepared = prepare_correction_step(&mut host, &mut pending, 1, [0.1, 0.0], [20.0, 30.0])
        .map_err(show)?;
    let (packet, report) = prepared.commit(); // Fixed output custody was reserved.
    let decoded = decode_correction(
        packet.as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(decoded.state.position, host.position());
    assert_eq!(decoded.state.delta, [0.0, 0.375, 0.0]);
    let original = pending.pending().ok_or("missing pending")?;
    let stamp = MotionStamp {
        snapshot: host.motion_snapshot().ok_or("missing motion")?,
        tick: host.motion_tick().ok_or("missing tick")?,
    };
    assert_eq!(original.motion_stamp(), Some(stamp));
    assert!(matches!(
        prepare_correction_step(&mut host, &mut pending, 2, [0.0; 2], [0.0; 2]),
        Err(MotionTransactionError::Pending(
            TeleportPendingError::ExistingPending
        ))
    ));
    assert_eq!(host.motion_tick(), Some(1));
    assert_eq!(pending.pending(), Some(original));
    let mut wrong = stamp;
    wrong.snapshot.vertical_velocity = 0.25;
    assert_eq!(
        pending
            .stage_motion_ack(
                decoded.id,
                report.actor_revision,
                report.world_revision,
                wrong
            )
            .err(),
        Some(TeleportPendingError::MotionMismatch)
    );
    let ack = pending
        .stage_motion_ack(
            decoded.id,
            report.actor_revision,
            report.world_revision,
            stamp,
        )
        .map_err(show)?;
    drop(ack);
    assert_eq!(pending.pending(), Some(original));
    let raw = encode_accept(
        TeleportAccept {
            id: decoded.id,
            position: decoded.state.position,
            yaw: 20.0,
            pitch: 30.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    let value = decode_accept(
        raw.as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    let mut wrong = value;
    wrong.position[1] += 0.5;
    assert!(matches!(
        prepare_motion_ack(&host, &mut pending, wrong),
        Err(MotionTransactionError::AckPosition)
    ));
    assert_eq!(pending.pending(), Some(original));
    wrong = value;
    wrong.yaw = f32::NAN;
    assert!(matches!(
        prepare_motion_ack(&host, &mut pending, wrong),
        Err(MotionTransactionError::AckRotation)
    ));
    assert_eq!(pending.pending(), Some(original));
    let ack = prepare_motion_ack(&host, &mut pending, value).map_err(show)?;
    assert_eq!(ack.pending(), original);
    drop(ack);
    assert_eq!(pending.pending(), Some(original));
    prepare_motion_ack(&host, &mut pending, value)
        .map_err(show)?
        .commit();
    assert_eq!(host.motion_tick(), Some(1));
    assert_eq!(host.motion_snapshot(), Some(stamp.snapshot));
    assert_eq!(pending.pending(), None);
    let next = host
        .prepare_motion_step(
            report.actor_revision,
            report.world_revision,
            2,
            [0.0; 2],
            256,
        )
        .map_err(show)?
        .commit();
    assert!(!next.motion.jumped);
    assert_eq!(next.motion.snapshot.position[1], 1.875);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(8)
    );
    Ok(())
}
