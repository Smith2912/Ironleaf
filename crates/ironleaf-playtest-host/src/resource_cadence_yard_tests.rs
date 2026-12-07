//! Original finite RED reproductions through deployed-policy framed paths.
//! Synthetic delivery schedules are not captured client/network timing.
#[cfg(test)]
#[path = "playable_legacy_journey_tests.rs"]
mod playable_legacy_journey_tests;
use super::*;
use crate::yard_policy::YardPolicy;
use ironleaf_host::tick_scheduler::{SessionTickDriver, TickDecision};

fn ready_normal_region() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    ready_normal_region_with(SessionPolicy::Railway60, YardPolicy::Legacy8)
}

fn ready_normal_region_with(
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (exchange, bootstrap) =
        crate::assembly::assemble_normal_region_preview(policy, yard_policy)?;
    let expected_staged_bytes = bootstrap.staged_bytes();
    let frames = bootstrap.initial_packet_count() + 1;
    let configuration = exchange.output_plan();
    let framed_bytes = expected_staged_bytes + 10 * frames;
    assert!(configuration.total_bytes + framed_bytes + 4096 <= 768 * 1024);
    let updates = framed_bytes.div_ceil(4096)
        + frames
        + configuration.maximum_cipher_updates(4096).map_err(show)?
        + 1;
    assert!(updates <= 256);
    assert!(bootstrap.has_ordered_region_loading());
    assert!(bootstrap.gameplay().host().editor().is_disposable_region());
    let trace = Rc::new(RefCell::new(Trace {
        cap: 4096,
        ..Trace::default()
    }));
    let now = Instant::now();
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
        bootstrap,
        now + Duration::from_secs(policy.whole_seconds().saturating_sub(1)),
    )
    .map_err(show)?;
    pump(&mut connection)?;
    inject(
        &mut connection,
        &trace,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        true,
    )?;
    inject(&mut connection, &trace, 3, &[], true)?;
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial teleport")?;
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    inject(&mut connection, &trace, 0x2c, &[], true)?;
    assert!(!connection.bootstrap().ready_for_actions());
    let mut count = 0;
    while !connection.bootstrap().batch_received() && count < 9 {
        assert!(!connection.observation().play_started);
        inject(&mut connection, &trace, 0x0b, &1_f32.to_be_bytes(), true)?;
        count += 1;
    }
    assert!(count > 1);
    assert!(connection.scheduling_ready());
    assert_eq!(connection.bootstrap().staged_bytes(), expected_staged_bytes);
    Ok((connection, trace))
}

#[test]
fn normal_region_private_assembly_acks_then_moves_and_places_across_east_seam() -> Result<(), String>
{
    use ironleaf_integration::{
        edit_owner::FULL_DEPTH_REGION_ENTRIES,
        normal_region::{AIR, GRASS},
    };
    use ironleaf_model::{BlockPos, ChunkPos};
    let (mut connection, trace) = ready_normal_region()?;
    {
        use ironleaf_integration::normal_region::{
            OAK_LEAVES, stage_disposable_editor_chunk_batch,
        };
        use ironleaf_java::core_profile::CandidateCoreProfile;
        use ironleaf_java::join::{JoinLimits, decode_join};
        use ironleaf_wire::frame::decode_uncompressed;
        let editor = connection.bootstrap().gameplay().host().editor();
        // Two exposed east-side leaf faces for a reproducible client check.
        for y in [61, 62] {
            assert_eq!(
                editor.block(BlockPos { x: 16, y, z: 7 }).map_err(show)?,
                OAK_LEAVES
            );
            assert_eq!(
                editor.block(BlockPos { x: 17, y, z: 7 }).map_err(show)?,
                AIR
            );
        }
        let expected = stage_disposable_editor_chunk_batch(
            editor,
            &CandidateCoreProfile::new().map_err(show)?,
            768 * 1024,
        )
        .map_err(show)?;
        let trace = trace.borrow();
        let mut input = trace.output.as_slice();
        let mut columns = std::collections::BTreeSet::new();
        let mut joined = false;
        let mut centered = false;
        while !input.is_empty() {
            let frame = decode_uncompressed(
                input,
                FrameLimits {
                    maximum_body_bytes: 131_072,
                    maximum_length_prefix_bytes: 5,
                },
            )
            .map_err(show)?
            .ok_or("partial output")?;
            input = &input[frame.consumed..];
            if frame.id == 0x32 {
                let join = decode_join(
                    frame.payload,
                    JoinLimits {
                        maximum_payload_bytes: 1024,
                        maximum_dimensions: 4,
                        maximum_identifier_bytes: 128,
                    },
                )
                .map_err(show)?;
                assert_eq!(join.fields().chunk_radius, 2);
                assert_eq!(join.fields().simulation_distance, 1);
                joined = true;
            } else if frame.id == 0x60 {
                assert!(joined && columns.is_empty());
                assert_eq!(frame.payload, &[0, 0]);
                centered = true;
            } else if frame.id == 0x2e {
                assert!(centered);
                let x = i32::from_be_bytes(frame.payload[..4].try_into().map_err(show)?);
                let z = i32::from_be_bytes(frame.payload[4..8].try_into().map_err(show)?);
                assert!(columns.insert((x, z)));
                let position = ChunkPos { x, z };
                assert_eq!(editor.contains_chunk(position), x.abs().max(z.abs()) <= 1);
                if let Some(resident) = expected.iter().find(|chunk| chunk.position == position) {
                    assert_eq!(
                        frame.payload, resident.payload,
                        "resident packet {position:?}"
                    );
                }
            }
        }
        assert!(joined);
        assert_eq!(
            columns,
            (-2..=2)
                .flat_map(|x| (-2..=2).map(move |z| (x, z)))
                .collect()
        );
    }
    let [x, y, z] = connection.bootstrap().gameplay().host().position();
    assert_eq!(x, 15.5);
    for step in 1..=2 {
        let event = ServerboundGameplay::Move(gameplay::Movement {
            position: Some([x + 0.3 * f64::from(step), y, z]),
            rotation: None,
            flags: 1,
        });
        let payload = gameplay::encode_serverbound(
            &event,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        inject(
            &mut connection,
            &trace,
            event.id(),
            payload.as_bytes(),
            true,
        )?;
        connection.tick().map_err(show)?;
        pump(&mut connection)?;
    }
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.motion_tick(), Some(2));
    assert!(host.position()[0] > 16.0);
    assert!(host.motion_snapshot().ok_or("motion")?.grounded);
    // Harvest one in-reach GRASS block to earn DIRT_ITEM (empty-handed spawn has no starter stack).
    let harvest_grass = (15..=17)
        .flat_map(|x| {
            (-1..=1).map(move |dz| BlockPos {
                x,
                y: y as i32 - 1,
                z: z.floor() as i32 + dz,
            })
        })
        .find(|&p| host.editor().block(p) == Ok(GRASS))
        .ok_or("expected in-reach GRASS to harvest before placement")?;
    let start_dig = ServerboundGameplay::Action(gameplay::PlayerAction {
        action: 0,
        sequence: 1,
        packed_position: ironleaf_java::packed_position::pack(
            harvest_grass.x,
            harvest_grass.y,
            harvest_grass.z,
        )
        .map_err(show)?,
        face: 1,
    });
    let start_dig_payload = gameplay::encode_serverbound(
        &start_dig,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(
        &mut connection,
        &trace,
        start_dig.id(),
        start_dig_payload.as_bytes(),
        true,
    )?;
    for _ in 0..18 {
        step(&mut connection)?;
    }
    let stop_dig = ServerboundGameplay::Action(gameplay::PlayerAction {
        action: 3,
        sequence: 2,
        packed_position: ironleaf_java::packed_position::pack(
            harvest_grass.x,
            harvest_grass.y,
            harvest_grass.z,
        )
        .map_err(show)?,
        face: 1,
    });
    let stop_dig_payload = gameplay::encode_serverbound(
        &stop_dig,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(
        &mut connection,
        &trace,
        stop_dig.id(),
        stop_dig_payload.as_bytes(),
        true,
    )?;
    // Walk close enough / wait pickup delay (40 ticks) so DIRT_ITEM enters inventory slot 0.
    for _ in 0..40 {
        step(&mut connection)?;
    }
    let host = connection.bootstrap().gameplay().host();
    if host.actor().map_err(show)?.inventory.slots()[0].is_none() {
        // Step onto harvested block's XZ so pickup radius (<= 2.0) collects it.
        let mut move_x = host.position()[0];
        let move_y = host.position()[1];
        let mut move_z = host.position()[2];
        for _ in 0..12 {
            let dx = (f64::from(harvest_grass.x) + 0.5 - move_x).clamp(-0.25, 0.25);
            let dz = (f64::from(harvest_grass.z) + 0.5 - move_z).clamp(-0.25, 0.25);
            if dx.abs() < 1e-6 && dz.abs() < 1e-6 {
                break;
            }
            move_x += dx;
            move_z += dz;
            send(
                &mut connection,
                &trace,
                ServerboundGameplay::Move(gameplay::Movement {
                    position: Some([move_x, move_y, move_z]),
                    rotation: None,
                    flags: 1,
                }),
            )?;
            step(&mut connection)?;
        }
    }
    let host = connection.bootstrap().gameplay().host();
    assert!(
        host.actor().map_err(show)?.inventory.slots()[0].is_some(),
        "expected harvested DIRT_ITEM in slot 0"
    );
    let floor = y as i32 - 1;
    let z = z.floor() as i32;
    let (support, target) = (17..=18)
        .flat_map(|x| (-1..=1).flat_map(move |dz| (-2..=2).map(move |dy| (x, dz, dy))))
        .find_map(|(x, dz, dy)| {
            let target = BlockPos {
                x,
                y: floor + dy + 1,
                z: z + dz,
            };
            let support = BlockPos {
                y: floor + dy,
                ..target
            };
            (host.editor().block(target) == Ok(AIR) && host.editor().block(support) == Ok(GRASS))
                .then_some((support, target))
        })
        .ok_or("placement cell in east resident")?;
    let event = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand: 0,
        sequence: 3,
        packed_position: ironleaf_java::packed_position::pack(support.x, support.y, support.z)
            .map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
    });
    let payload = gameplay::encode_serverbound(
        &event,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(
        &mut connection,
        &trace,
        event.id(),
        payload.as_bytes(),
        true,
    )?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(
        host.editor().block(target),
        Ok(ironleaf_integration::normal_region::DIRT)
    );
    assert_eq!(host.editor().revision(), 2);
    assert!(host.actor().map_err(show)?.inventory.slots()[0].is_none());
    assert!(
        host.editor()
            .capture_resident_projection_source(ChunkPos { x: 1, z: 0 }, FULL_DEPTH_REGION_ENTRIES)
            .map_err(show)?
            .entries
            .iter()
            .any(|(pos, state)| {
                i32::from(pos.x) == target.x - 16
                    && pos.y == target.y
                    && i32::from(pos.z) == target.z
                    && *state == ironleaf_integration::normal_region::DIRT
            })
    );
    Ok(())
}

#[test]
fn normal_region_held_sprint_jump_queues_the_second_ascent_two_ticks_early() -> Result<(), String> {
    for release_at in [9, 10, 11] {
        let (mut connection, trace) = ready_normal_region()?;
        let [x, y, z] = connection.bootstrap().gameplay().host().position();
        inject(&mut connection, &trace, 0x2b, &[0x51], true)?;
        for _ in 0..release_at {
            connection.tick().map_err(show)?;
            pump(&mut connection)?;
        }
        let impulse = 0.41999998688697815;
        let second_y = y + impulse + (impulse - 0.08) * 0.9800000190734863;
        if release_at == 9 {
            send(
                &mut connection,
                &trace,
                ServerboundGameplay::Move(gameplay::Movement {
                    position: Some([x + 0.4, y + impulse, z]),
                    rotation: None,
                    flags: 0,
                }),
            )?;
            let gameplay = connection.bootstrap().gameplay();
            assert!(gameplay.pending_teleport().is_some());
            assert_eq!(gameplay.host().motion_tick(), Some(9));
            continue;
        }
        for position in [[x + 0.4, y + impulse, z], [x + 0.7, second_y, z]] {
            send(
                &mut connection,
                &trace,
                ServerboundGameplay::Move(gameplay::Movement {
                    position: Some(position),
                    rotation: None,
                    flags: 0,
                }),
            )?;
            assert!(
                connection
                    .bootstrap()
                    .gameplay()
                    .pending_teleport()
                    .is_none(),
                "early ascent was corrected at server tick {release_at}"
            );
        }
        for tick in (release_at + 1)..=14 {
            connection.tick().map_err(show)?;
            pump(&mut connection)?;
            let gameplay = connection.bootstrap().gameplay();
            let host = gameplay.host();
            assert_eq!(host.motion_tick(), Some(tick));
            assert!(
                gameplay.pending_teleport().is_none(),
                "corrected on tick {tick}"
            );
            let position = host.position();
            if tick <= 12 {
                assert_eq!(position[0], x);
                assert_eq!(host.motion_snapshot().ok_or("motion")?.grounded, tick == 12);
            } else if tick == 13 {
                assert_eq!(position, [x + 0.4, y + impulse, z]);
            } else {
                assert_eq!(position, [x + 0.7, second_y, z]);
                assert!(position[0] >= 16.0);
            }
        }
    }
    Ok(())
}

#[test]
fn normal_region_breaks_grass_and_harvests_generated_stone() -> Result<(), String> {
    use ironleaf_integration::normal_region::{AIR, GRASS, STONE};
    use ironleaf_model::BlockPos;
    let (mut connection, trace) = ready_normal_region()?;
    let grass = BlockPos { x: 16, y: 55, z: 4 };
    let stone = BlockPos { x: 18, y: 56, z: 3 };
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(grass), Ok(GRASS));
    assert_eq!(host.editor().block(stone), Ok(STONE));
    assert_eq!(host.editor().block(BlockPos { z: 4, ..stone }), Ok(AIR));
    let start = host
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger;
    let dig = |at: BlockPos, action, sequence| {
        Ok::<_, String>(ServerboundGameplay::Action(gameplay::PlayerAction {
            action,
            sequence,
            packed_position: ironleaf_java::packed_position::pack(at.x, at.y, at.z)
                .map_err(show)?,
            face: 3,
        }))
    };
    send(&mut connection, &trace, dig(grass, 0, 1)?)?;
    send(&mut connection, &trace, dig(grass, 3, 2)?)?;
    let (_, attempt) = connection
        .bootstrap()
        .gameplay()
        .pending_mining_finish()
        .ok_or("delayed grass finish")?;
    assert_eq!(attempt.completion_at(), Some(17));
    for _ in 0..17 {
        step(&mut connection)?;
    }
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(grass),
        Ok(GRASS)
    );
    step(&mut connection)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(grass), Ok(AIR));
    let [grass_drop] = host.ground_items() else {
        return Err("one dirt drop expected after breaking grass".into());
    };
    assert_eq!(grass_drop.position, grass);
    assert_eq!(
        grass_drop.stack.item(),
        ironleaf_integration::normal_region::DIRT_ITEM
    );
    assert_eq!(grass_drop.stack.count(), 1);

    // Empty-handed STONE takes 150 ticks (7.5s) and destroys the block without dropping cobblestone.
    send(&mut connection, &trace, dig(stone, 0, 3)?)?;
    for _ in 0..150 {
        step(&mut connection)?;
    }
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(stone),
        Ok(STONE)
    );
    send(&mut connection, &trace, dig(stone, 3, 4)?)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(stone), Ok(AIR));
    assert_eq!(host.editor().revision(), 2);
    let [grass_drop] = host.ground_items() else {
        return Err("empty-hand stone break destroys stone without dropping cobblestone".into());
    };
    assert_eq!(grass_drop.position, grass);
    assert_eq!(
        grass_drop.stack.item(),
        ironleaf_integration::normal_region::DIRT_ITEM
    );
    assert_eq!(grass_drop.stack.count(), 1);
    let after = host
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger;
    assert_eq!(after.material_budget, start.material_budget);
    assert_eq!(after.destroyed_material, start.destroyed_material + 1);
    assert_eq!(after.spent_wear, start.spent_wear);
    Ok(())
}

fn legacy_ready() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    legacy_ready_with_initial_input(&[])
}

fn legacy_ready_with_initial_input(
    inputs: &[u8],
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (exchange, bootstrap) = crate::assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        crate::gameplay_mode::GameplayMode::ResourceYardLegacy8 {
            profile: crate::assembly::resource_yard_motion_profile()?,
        },
    )?;
    assert_eq!(bootstrap.gameplay().mapping().fill_id, 14);
    assert_eq!(bootstrap.gameplay().mapping().item_id, 62);
    assert_eq!(
        bootstrap
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .max_count(),
        8
    );
    let trace = Rc::new(RefCell::new(Trace {
        cap: 127,
        ..Trace::default()
    }));
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
        bootstrap,
        Instant::now() + Duration::from_secs(77),
    )
    .map_err(show)?;
    pump(&mut connection)?;
    inject(
        &mut connection,
        &trace,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        true,
    )?;
    inject(&mut connection, &trace, 3, &[], true)?;
    inject(&mut connection, &trace, 0x0b, &1f32.to_be_bytes(), true)?;
    inject(&mut connection, &trace, 0x2c, &[], true)?;
    for &flags in inputs {
        inject(
            &mut connection,
            &trace,
            ironleaf_java::play_player_input::PACKET_ID,
            &[flags],
            true,
        )?;
        assert!(!connection.observation().play_started);
        assert!(!connection.bootstrap().ready_for_actions());
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_tick(),
            Some(0)
        );
        assert_eq!(
            connection.bootstrap().gameplay().host().position(),
            [8.5, 1.0, 8.5]
        );
    }
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial")?;
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    assert!(connection.bootstrap().ready_for_actions());
    assert!(connection.scheduling_ready());
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none()
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.5, 1.0, 8.5]
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    trace.borrow_mut().cap = 4096;
    Ok((connection, trace))
}

#[test]
fn initial_held_jump_survives_loading_ack_without_granting_early_motion() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready_with_initial_input(&[0x10])?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .ground_controls()
            .jump_requested
    );
    connection.tick().map_err(show)?;
    pump(&mut connection)?;
    let motion = connection
        .bootstrap()
        .gameplay()
        .host()
        .motion_snapshot()
        .ok_or("motion")?;
    assert!(
        motion.position[1] > 1.0,
        "first admitted tick must use retained held jump"
    );
    assert!(!motion.grounded);
    assert!(trace.borrow().input.is_empty());
    Ok(())
}

#[test]
fn released_initial_jump_does_not_create_a_phantom_impulse() -> Result<(), String> {
    let (mut connection, _) = legacy_ready_with_initial_input(&[0x10, 0])?;
    connection.tick().map_err(show)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.5, 1.0, 8.5]
    );
    Ok(())
}
fn movement(x: f64) -> ServerboundGameplay {
    ServerboundGameplay::Move(gameplay::Movement {
        position: Some([x, 1.0, 8.5]),
        rotation: None,
        flags: 0,
    })
}
fn dig(action: u8, sequence: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::Action(gameplay::PlayerAction {
        action,
        sequence,
        packed_position: ironleaf_java::packed_position::pack(10, 0, 8).map_err(show)?,
        face: 1,
    }))
}

#[test]
fn due_interval_survives_actual_transport_backpressure() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    // One explicit setup interval stages the original health output. No client
    // packet is treated as time; the following clock starts from this model.
    connection.tick().map_err(show)?;
    trace.borrow_mut().cap = 0;
    assert!(matches!(
        connection.poll().map_err(show)?,
        DiagnosticProgress::Pending
    ));
    assert!(connection.observation().pending_output_bytes > 0);
    assert!(connection.scheduling_ready()); // The real native-loop predicate.
    let before = connection.bootstrap().gameplay().host().motion_tick();
    let mut driver = SessionTickDriver::new(0, 1_000_000_000, 50_000_000).map_err(show)?;
    assert!(matches!(
        driver
            .poll(
                0,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    assert!(matches!(
        driver
            .poll(
                50_000_000,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Ready(_)
    ));
    // Actual BoundedConnection, not a fake tick callback, refuses the write.
    assert!(matches!(
        connection.tick(),
        Err(
            ironleaf_host::diagnostic_connection::DiagnosticError::Bootstrap(
                ironleaf_host::candidate_bootstrap::BootstrapError::OutputPending
            )
        )
    ));
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        before
    );
    trace.borrow_mut().cap = 1;
    pump(&mut connection)?;
    assert!(
        matches!(
            driver
                .poll(
                    51_000_000,
                    connection.scheduling_ready(),
                    connection.bootstrap().gameplay().ground_tick()
                )
                .map_err(show)?,
            TickDecision::Ready(_)
        ),
        "a real deferred step must retain its already-due server interval"
    );
    Ok(())
}

#[test]
fn due_interval_survives_actual_correction_ack_readiness_gate() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut gated = SessionTickDriver::new(0, 1_000_000_000, 50_000_000).map_err(show)?;
    assert!(matches!(
        gated
            .poll(
                0,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    // Intentionally excessive motion requires the existing correction protocol.
    send(&mut connection, &trace, movement(9.5))?;
    assert!(!connection.scheduling_ready());
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("correction")?;
    assert!(matches!(
        gated
            .poll(
                50_000_000,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    assert!(connection.scheduling_ready());
    assert!(
        matches!(
            gated
                .poll(
                    51_000_000,
                    connection.scheduling_ready(),
                    connection.bootstrap().gameplay().ground_tick()
                )
                .map_err(show)?,
            TickDecision::Ready(_)
        ),
        "readiness must not consume an uncommitted interval"
    );
    Ok(())
}

#[test]
fn two_framed_normal_walk_segments_in_one_burst_use_two_trusted_intervals() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut burst = Vec::new();
    for x in [8.7, 8.9] {
        let packet = movement(x);
        let body = gameplay::encode_serverbound(
            &packet,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        burst.extend(frame(packet.id(), body.as_bytes())?);
    }
    trace.borrow_mut().input.push_back(burst);
    pump(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0),
        "packets alone grant no server time"
    );
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none(),
        "two individually valid walking segments must queue without a false correction"
    );
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .position,
        [8.7, 1.0, 8.5]
    );
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .position,
        [8.9, 1.0, 8.5]
    );
    Ok(())
}

#[test]
fn within_reach_validated_cell_crossing_keeps_original_mining_deadline_and_single_effect()
-> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    for x in [8.7, 8.9] {
        send(&mut connection, &trace, movement(x))?;
        step(&mut connection)?;
    }
    let original = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .revision;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(2)
    );
    send(&mut connection, &trace, dig(0, 1)?)?;
    send(&mut connection, &trace, movement(9.1))?;
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .revision,
        original + 1
    );
    for _ in 0..9 {
        step(&mut connection)?;
    }
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(12)
    );
    send(&mut connection, &trace, dig(3, 2)?)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|stack| stack.wear())
            .map(|wear| wear.damage()),
        Some(1),
        "the same validated within-reach walk must not restart a legitimate mining attempt"
    );
    assert_eq!(host.ground_items().len(), 1);
    assert_eq!(
        host.editor()
            .block(ironleaf_model::BlockPos { x: 10, y: 0, z: 8 })
            .map_err(show)?,
        ironleaf_model::BlockState(2)
    );
    Ok(())
}

fn queued_controls_transition(before: u8, after: u8, x: f64) -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    inject(&mut connection, &trace, 0x2b, &[before], true)?;
    send(&mut connection, &trace, movement(x))?;
    inject(&mut connection, &trace, 0x2b, &[after], true)?;
    let current = connection.bootstrap().gameplay().ground_controls();
    assert_eq!(current.sprinting, after & 64 != 0);
    assert_eq!(current.crouching, after & 32 != 0);
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    step(&mut connection)?;
    let gameplay = connection.bootstrap().gameplay();
    assert!(
        gameplay.pending_teleport().is_none(),
        "a validated earlier movement segment must retain its original controls"
    );
    assert_eq!(gameplay.host().motion_tick(), Some(1));
    assert_eq!(gameplay.host().position(), [x, 1.0, 8.5]);
    assert_eq!(
        gameplay.ground_controls(),
        current,
        "completing the earlier segment must also retain the later accepted control intent"
    );
    Ok(())
}

#[test]
fn queued_sprint_then_walk_keeps_earlier_sprint_allowance_and_later_walk_intent()
-> Result<(), String> {
    queued_controls_transition(64, 0, 8.9)
}

#[test]
fn queued_crouch_then_stand_keeps_both_accepted_intents_in_order() -> Result<(), String> {
    queued_controls_transition(32, 0, 8.6)
}

#[test]
fn queued_walk_then_crouch_keeps_earlier_walk_allowance_and_later_stance() -> Result<(), String> {
    queued_controls_transition(0, 32, 8.7)
}

fn driven_interval(
    connection: &mut BoundedConnection<Script>,
    driver: &mut SessionTickDriver,
    now: &mut u64,
) -> Result<(), String> {
    let before = connection.bootstrap().gameplay().ground_tick();
    *now += 50_000_000;
    for _ in 0..32 {
        match driver
            .poll(
                *now,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick(),
            )
            .map_err(show)?
        {
            TickDecision::Ready(_) => {
                connection.tick().map_err(show)?;
                pump(connection)?;
            }
            other => return Err(format!("uncommitted due interval: {other:?}")),
        }
        if connection.bootstrap().gameplay().ground_tick() == before + 1 {
            assert!(matches!(
                driver
                    .poll(*now, connection.scheduling_ready(), before + 1)
                    .map_err(show)?,
                TickDecision::Wait { .. }
            ));
            return Ok(());
        }
    }
    Err("bounded interval failed to commit".into())
}

#[test]
fn shared_clock_controls_walk_mine_collect_build_and_record_reconnect() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut driver = SessionTickDriver::new(0, 10_000_000_000, 50_000_000).map_err(show)?;
    let mut now = 0;
    assert!(matches!(
        driver
            .poll(now, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    for (before, after, x) in [(64, 0, 8.9), (0, 32, 9.1), (32, 0, 9.2)] {
        inject(&mut connection, &trace, 0x2b, &[before], true)?;
        send(&mut connection, &trace, movement(x))?;
        inject(&mut connection, &trace, 0x2b, &[after], true)?;
        driven_interval(&mut connection, &mut driver, &mut now)?;
        assert_eq!(
            connection.bootstrap().gameplay().host().position(),
            [x, 1.0, 8.5]
        );
        assert!(
            connection
                .bootstrap()
                .gameplay()
                .pending_teleport()
                .is_none()
        );
    }
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    send(&mut connection, &trace, dig(0, 1)?)?;
    let mut burst = Vec::new();
    for x in [9.4, 9.6] {
        let packet = movement(x);
        let body = gameplay::encode_serverbound(
            &packet,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        burst.extend(frame(packet.id(), body.as_bytes())?);
    }
    trace.borrow_mut().input.push_back(burst);
    pump(&mut connection)?;
    assert_eq!(connection.bootstrap().gameplay().ground_tick(), 3);
    for _ in 0..10 {
        driven_interval(&mut connection, &mut driver, &mut now)?;
    }
    assert_eq!(connection.bootstrap().gameplay().ground_tick(), 13);
    send(&mut connection, &trace, dig(3, 2)?)?;
    let target = BlockPos { x: 10, y: 0, z: 8 };
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(2));
    assert_eq!(host.ground_items().len(), 1);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    for _ in 0..11 {
        driven_interval(&mut connection, &mut driver, &mut now)?;
    }
    let host = connection.bootstrap().gameplay().host();
    assert!(host.ground_items().is_empty());
    let material_units: u64 = host
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .flatten()
        .filter(|stack| stack.wear().is_none())
        .map(|stack| u64::from(stack.count()))
        .sum();
    assert_eq!(material_units, 9);
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(0),
    )?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(10, -1, 8).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 3,
        }),
    )?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
    let inventory = host.actor().map_err(show)?.inventory.clone();
    assert_eq!(
        inventory
            .slots()
            .iter()
            .flatten()
            .filter(|stack| stack.wear().is_none())
            .map(|stack| u64::from(stack.count()))
            .sum::<u64>(),
        8
    );
    let position = host.position();
    let resources = host.resource_snapshot().map_err(show)?;
    let saved =
        SessionCustody::from_motion_parts(connection.close_into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.item_count(), 9);
    let bytes = ironleaf_storage::playable::encode_playable_record(&record(&saved)?, LIMITS)
        .map_err(show)?;
    let parsed =
        ironleaf_storage::playable::decode_playable_record(&bytes, LIMITS).map_err(show)?;
    let restored = SessionCustody::from_record(&parsed, 1).map_err(show)?;
    let (_, template) = crate::assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        crate::gameplay_mode::GameplayMode::ResourceYardLegacy8 {
            profile: crate::assembly::resource_yard_motion_profile()?,
        },
    )?;
    let mut resumed = crate::assembly::bootstrap_from_template(&restored, &template)?;
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        resources
    );
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &inventory
    );
    assert_eq!(resumed.gameplay().host().position(), position);
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .editor()
            .block(target)
            .map_err(show)?,
        BlockState(9)
    );
    assert!(!resumed.ready_for_actions());
    ready_bootstrap(&mut resumed)?;
    assert!(resumed.ready_for_actions());
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &inventory
    );
    Ok(())
}

#[test]
fn replayed_finish_refuses_and_terminal_custody_keeps_one_effect() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    send(&mut connection, &trace, dig(0, 1)?)?;
    for _ in 0..10 {
        step(&mut connection)?;
    }
    send(&mut connection, &trace, dig(3, 2)?)?;
    assert!(send(&mut connection, &trace, dig(3, 2)?).is_err());
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.ground_items().len(), 1);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    let parts = connection.close_into_session_parts().map_err(show)?;
    let resources = parts.resources.ok_or("retained resources")?;
    assert_eq!(resources.ground.entries.len(), 1);
    assert_eq!(resources.ledger.spent_wear, 1);
    Ok(())
}

fn mining_guard_fixture() -> Result<
    (
        ironleaf_integration::fractional_survival::FractionalSurvival,
        ironleaf_integration::mining_progress::MiningProgress,
    ),
    String,
> {
    use ironleaf_integration::{
        fractional_survival::FractionalSurvival, mining_progress::MiningProgress,
    };
    let (connection, _) = legacy_ready()?;
    let host = connection.bootstrap().gameplay().host();
    let config = host.resource_config().ok_or("resource config")?;
    let context = host.context();
    let parts = connection.close_into_session_parts().map_err(show)?;
    let mut owner = FractionalSurvival::restore_resource_mode(
        parts,
        context,
        config,
        Some((crate::assembly::resource_yard_motion_profile()?, 0)),
    )
    .map_err(show)?;
    let mut progress = MiningProgress::new(config.profile(), config.timing());
    progress.select_slot(1).map_err(show)?;
    for tick in 1..=2 {
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        owner
            .prepare_motion_step_with_mining(&mut progress, (ar, wr), tick, [0.2, 0.0], 256, None)
            .map_err(show)?
            .commit();
    }
    owner
        .prepare_mining_start(&mut progress, 1, BlockPos { x: 10, y: 0, z: 8 })
        .map_err(show)?
        .commit()
        .map_err(show)?;
    Ok((owner, progress))
}

#[test]
fn actual_motion_mining_guard_discard_and_refusals_preserve_every_owner() -> Result<(), String> {
    let (mut owner, mut progress) = mining_guard_fixture()?;
    // Include an already receipted early finish in the retained history.
    owner
        .prepare_pending_mining_finish(&mut progress, 2, BlockPos { x: 10, y: 0, z: 8 })
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let before = (
        owner.motion_snapshot(),
        owner.motion_tick(),
        owner.position(),
        owner.actor().map_err(show)?.revision,
        owner.actor().map_err(show)?.inventory.clone(),
        owner.resource_snapshot().map_err(show)?,
        progress.attempt(),
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    let ar = before.3;
    let wr = owner.editor().revision();
    for (actor, world, tick, budget) in [
        (ar + 1, wr, 3, 256),
        (ar, wr + 1, 3, 256),
        (ar, wr, 2, 256),
        (ar, wr, 4, 256),
        (ar, wr, 3, 0),
    ] {
        assert!(
            owner
                .prepare_motion_step_with_mining(
                    &mut progress,
                    (actor, world),
                    tick,
                    [0.2, 0.0],
                    budget,
                    None
                )
                .is_err()
        );
    }
    let prepared = owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.2, 0.0], 256, None)
        .map_err(show)?;
    assert_eq!(prepared.preview().actor_revision, ar + 1);
    prepared.discard(); // Denied output admission publishes no prepared owner.
    assert_eq!(
        (
            owner.motion_snapshot(),
            owner.motion_tick(),
            owner.position(),
            owner.actor().map_err(show)?.revision,
            owner.actor().map_err(show)?.inventory.clone(),
            owner.resource_snapshot().map_err(show)?,
            progress.attempt(),
            progress.pending_finish(),
            progress.last_sequence(),
            progress.pending_ack()
        ),
        before
    );
    owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.2, 0.0], 256, None)
        .map_err(show)?
        .commit();
    let old = before.6.ok_or("original attempt")?;
    let next = progress.attempt().ok_or("continued attempt")?;
    assert_eq!(
        (
            next.started_at(),
            next.ready_at(),
            next.completion_at(),
            next.held(),
            next.selected_slot()
        ),
        (2, 12, Some(16), old.held(), 1)
    );
    assert_eq!(next.custody().actor_revision, ar + 1);
    assert_eq!(next.custody().target, old.custody().target);
    assert_eq!(next.custody().world_revision, old.custody().world_revision);
    assert_eq!(
        (progress.last_sequence(), progress.pending_ack()),
        (Some(2), Some(2))
    );
    assert_eq!(
        progress.pending_finish().map(|(sequence, _)| sequence),
        Some(2)
    );
    Ok(())
}

#[test]
fn motion_continuity_cannot_rescue_generic_stale_actor_or_selection_change() -> Result<(), String> {
    for selection in [false, true] {
        let (mut owner, mut progress) = mining_guard_fixture()?;
        let old = progress.attempt().ok_or("attempt")?;
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        if selection {
            progress.select_slot(0).map_err(show)?;
            progress.select_slot(1).map_err(show)?;
        }
        // The old generic API deliberately does not convey mining continuity.
        owner
            .prepare_motion_step(ar, wr, 3, [0.2, 0.0], 256)
            .map_err(show)?
            .commit();
        let actual = owner.actor().map_err(show)?.revision;
        assert_eq!(actual, ar + 1);
        owner
            .prepare_motion_step_with_mining(&mut progress, (actual, wr), 4, [0.0; 2], 256, None)
            .map_err(show)?
            .commit();
        if selection {
            assert_eq!(progress.attempt(), None);
        } else {
            assert_eq!(progress.attempt(), Some(old));
        }
        assert_eq!(progress.last_sequence(), Some(1));
        assert_eq!(owner.ground_items().len(), 0);
        assert_eq!(
            owner.actor().map_err(show)?.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(0)
        );
    }
    Ok(())
}

#[test]
fn validated_walk_out_of_reach_cancels_progress_without_restricting_movement() -> Result<(), String>
{
    let (mut owner, mut progress) = mining_guard_fixture()?;
    for tick in 3..=9 {
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        owner
            .prepare_motion_step_with_mining(&mut progress, (ar, wr), tick, [-0.3, 0.0], 256, None)
            .map_err(show)?
            .commit();
    }
    assert!(owner.position()[0] < 7.0);
    assert_eq!(owner.motion_tick(), Some(9));
    assert_eq!(progress.attempt(), None);
    assert_eq!(progress.pending_finish(), None);
    assert_eq!(
        (progress.last_sequence(), progress.pending_ack()),
        (Some(1), Some(1))
    );
    assert_eq!(owner.ground_items().len(), 0);
    Ok(())
}

#[test]
fn airborne_mining_retimes_original_custody_and_discard_grants_no_credit() -> Result<(), String> {
    use ironleaf_sim::ground_locomotion::GroundControls;
    let (mut owner, mut progress) = mining_guard_fixture()?;
    let target = BlockPos { x: 10, y: 0, z: 8 };
    owner
        .prepare_pending_mining_finish(&mut progress, 2, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let original = progress.attempt().ok_or("attempt")?;
    assert_eq!(
        (
            original.started_at(),
            original.ready_at(),
            original.completion_at()
        ),
        (2, 12, Some(16))
    );
    owner
        .prepare_motion_controls(GroundControls {
            jump_requested: true,
            ..Default::default()
        })
        .map_err(show)?
        .commit();
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    let before = owner.motion_snapshot();
    let preview = owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.0; 2], 256, None)
        .map_err(show)?;
    assert!(preview.preview().motion.jumped);
    preview.discard();
    assert_eq!(owner.motion_snapshot(), before);
    assert_eq!(owner.motion_tick(), Some(2));
    assert_eq!(progress.attempt(), Some(original));
    owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.0; 2], 256, None)
        .map_err(show)?
        .commit();
    let air = progress.attempt().ok_or("airborne custody retained")?;
    assert_eq!(
        (air.started_at(), air.ready_at(), air.completion_at()),
        (2, 54, Some(76))
    );
    assert_eq!(
        (air.selected_slot(), air.held(), air.custody().target),
        (original.selected_slot(), original.held(), target)
    );
    assert_eq!(progress.pending_finish().map(|p| p.0), Some(2));
    owner
        .prepare_motion_controls(GroundControls::default())
        .map_err(show)?
        .commit();
    let mut landed = false;
    for tick in 4..=18 {
        let ar = owner.actor().map_err(show)?.revision;
        owner
            .prepare_motion_step_with_mining(&mut progress, (ar, wr), tick, [0.0; 2], 256, None)
            .map_err(show)?
            .commit();
        if owner.motion_snapshot().is_some_and(|s| s.grounded) {
            landed = true;
            break;
        }
    }
    assert!(landed);
    let ground = progress.attempt().ok_or("landed custody retained")?;
    assert_eq!(
        (
            ground.started_at(),
            ground.ready_at(),
            ground.completion_at()
        ),
        (2, 12, Some(16))
    );
    assert_eq!(progress.last_sequence(), Some(2));
    assert!(owner.ground_items().is_empty());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(0)
    );
    Ok(())
}

#[test]
fn framed_jump_dig_and_early_stop_complete_once_after_landing() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    inject(&mut connection, &trace, 0x2b, &[0x10], true)?;
    step(&mut connection)?;
    assert!(
        !connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .grounded
    );
    send(&mut connection, &trace, dig(0, 1)?)?;
    let start = connection
        .diagnostics()
        .last_mining_action
        .ok_or("start trace")?;
    assert_eq!(
        (start.selected, start.grounded, start.outcome),
        (1, Some(false), "accepted")
    );
    assert_eq!(start.attempt.ok_or("air start")?.ready_at(), 53);
    send(&mut connection, &trace, dig(3, 2)?)?;
    assert_eq!(
        connection
            .diagnostics()
            .last_mining_action
            .ok_or("finish trace")?
            .outcome,
        "accepted"
    );
    inject(&mut connection, &trace, 0x2b, &[0], true)?;
    // No effect at early STOP, nor on any interval before the committed
    // full threshold is serviced. Final-only conservation cannot prove this.
    for index in 0..=14 {
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(
            host.editor()
                .block(BlockPos { x: 10, y: 0, z: 8 })
                .map_err(show)?,
            BlockState(9),
            "premature block mutation at index{index}"
        );
        assert!(
            host.ground_items().is_empty(),
            "premature drop at index{index}"
        );
        assert_eq!(
            host.actor().map_err(show)?.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(0),
            "premature wear at index{index}"
        );
        if index != 14 {
            step(&mut connection)?;
        }
    }
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(15)
    );
    // Completion observes the already committed full threshold, then owes the
    // next interval. Neither early STOP nor publishing the effect supplies time.
    step(&mut connection)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(
        host.editor()
            .block(BlockPos { x: 10, y: 0, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    assert_eq!(host.ground_items().len(), 1);
    Ok(())
}

#[test]
fn released_after_loading_ack_before_first_earned_interval_does_not_jump() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready_with_initial_input(&[0x10])?;
    inject(&mut connection, &trace, 0x2b, &[0], true)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    step(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.5, 1.0, 8.5]
    );
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .grounded
    );
    Ok(())
}

#[test]
fn framed_held_jump_repeats_across_landings_without_packet_time_credit() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready_with_initial_input(&[0x10])?;
    let mut driver = SessionTickDriver::new(0, 5_000_000_000, 50_000_000).map_err(show)?;
    let mut now = 0;
    assert!(matches!(
        driver
            .poll(0, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    let mut previous_grounded = true;
    let mut launches = 0;
    for tick in 1..=40 {
        let before = connection.bootstrap().gameplay().host().motion_snapshot();
        // Repeated held advisories introduce no new rising edge or interval.
        for _ in 0..2 {
            inject(&mut connection, &trace, 0x2b, &[0x10], true)?;
        }
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_snapshot(),
            before
        );
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_tick(),
            Some(tick - 1)
        );
        driven_interval(&mut connection, &mut driver, &mut now)?;
        let current = connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?;
        if previous_grounded && !current.grounded {
            launches += 1;
        }
        previous_grounded = current.grounded;
        assert!(
            connection
                .bootstrap()
                .gameplay()
                .pending_teleport()
                .is_none()
        );
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_tick(),
            Some(tick)
        );
    }
    assert!(
        launches >= 2,
        "framed held input must launch again after authoritative landing"
    );
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(0)
    );
    Ok(())
}

#[test]
fn alpha30_material64_region_preview_assembly_sets_cap_64_and_alpha30_policy() -> Result<(), String>
{
    let (_, bootstrap) = crate::assembly::assemble_normal_region_preview(
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
    )?;
    assert_eq!(bootstrap.policy(), SessionPolicy::Alpha30);
    assert!(bootstrap.has_ordered_region_loading());
    let host = bootstrap.gameplay().host();
    let actor = host.actor().map_err(show)?;
    assert_eq!(actor.inventory.max_count(), 64);
    assert!(actor.inventory.slots().iter().all(Option::is_none));
    let snapshot = host.resource_snapshot().map_err(show)?.ok_or("resources")?;
    assert_eq!(snapshot.ledger.profile.resource_stack_limit(), 64);
    let (_, surface_bootstrap) = crate::assembly::assemble_normal_surface_preview(
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
    )?;
    assert_eq!(surface_bootstrap.policy(), SessionPolicy::Alpha30);
    let surface_actor = surface_bootstrap.gameplay().host().actor().map_err(show)?;
    assert_eq!(surface_actor.inventory.max_count(), 64);
    assert_eq!(
        surface_actor.inventory.slots()[0].map(|s| s.count()),
        Some(8)
    );
    assert!(
        surface_actor.inventory.slots()[1]
            .and_then(|s| s.wear())
            .is_some()
    );
    Ok(())
}

#[test]
fn normal_region_breaks_dirt_log_leaves_short_grass_and_replaces_short_grass() -> Result<(), String>
{
    use ironleaf_integration::normal_region::{AIR, DIRT, GRASS, OAK_LEAVES, OAK_LOG, SHORT_GRASS};
    let (mut connection, trace) =
        ready_normal_region_with(SessionPolicy::Alpha30, YardPolicy::Material64)?;
    let [sx, sy, sz] = connection.bootstrap().gameplay().host().position();
    let spawn_x = sx.floor() as i32;
    let spawn_y = sy as i32;
    let spawn_z = sz.floor() as i32;

    // Select the stone pickaxe (slot 1): non-stone blocks must still use hand-rule (0 wear).
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    let mut next_seq = 1_i32;
    fn break_timed(
        connection: &mut BoundedConnection<Script>,
        trace: &Rc<RefCell<Trace>>,
        next_seq: &mut i32,
        pos: BlockPos,
        ticks: u32,
    ) -> Result<(), String> {
        let start_seq = *next_seq;
        *next_seq += 1;
        let start = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 0,
            packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(show)?,
            face: 1,
            sequence: start_seq,
        });
        send(connection, trace, start)?;
        for _ in 0..ticks {
            step(connection)?;
            reply_pending_keepalive(connection, trace)?;
        }
        let stop_seq = *next_seq;
        *next_seq += 1;
        let stop = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 3,
            packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(show)?,
            face: 1,
            sequence: stop_seq,
        });
        send(connection, trace, stop)?;
        Ok(())
    }

    // 1. Break GRASS at (spawn_x + 1, spawn_y - 1, spawn_z) and then DIRT directly below it.
    let grass_pos = BlockPos {
        x: spawn_x + 1,
        y: spawn_y - 1,
        z: spawn_z,
    };
    let dirt_pos = BlockPos {
        y: spawn_y - 2,
        ..grass_pos
    };
    {
        let editor = connection.bootstrap().gameplay().host().editor();
        assert_eq!(editor.block(grass_pos), Ok(GRASS));
        assert_eq!(editor.block(dirt_pos), Ok(DIRT));
    }
    break_timed(&mut connection, &trace, &mut next_seq, grass_pos, 18)?;
    break_timed(&mut connection, &trace, &mut next_seq, dirt_pos, 15)?;
    {
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(host.editor().block(grass_pos), Ok(AIR));
        assert_eq!(host.editor().block(dirt_pos), Ok(AIR));
    }

    // 2. Walk cleanly (<= 0.25/tick) to reach east-seam OAK_LEAVES, OAK_LOG, and SHORT_GRASS.
    fn step_toward(
        connection: &mut BoundedConnection<Script>,
        trace: &Rc<RefCell<Trace>>,
        tx: f64,
        tz: f64,
    ) -> Result<(), String> {
        for _ in 0..32 {
            let [px, py, pz] = connection.bootstrap().gameplay().host().position();
            let dx = (tx - px).clamp(-0.25, 0.25);
            let dz = (tz - pz).clamp(-0.25, 0.25);
            if dx.abs() < 1e-6 && dz.abs() < 1e-6 {
                break;
            }
            let move_pkt = ServerboundGameplay::Move(gameplay::Movement {
                position: Some([px + dx, py, pz + dz]),
                rotation: None,
                flags: 1,
            });
            send(connection, trace, move_pkt)?;
            step(connection)?;
        }
        Ok(())
    }
    let in_reach = |pos: BlockPos, actor: [f64; 3]| -> bool {
        (f64::from(pos.x) - actor[0]).abs() <= 3.0
            && (f64::from(pos.y) - actor[1]).abs() <= 3.0
            && (f64::from(pos.z) - actor[2]).abs() <= 3.0
    };
    step_toward(&mut connection, &trace, 15.5, 6.5)?;
    let pos_now = connection.bootstrap().gameplay().host().position();
    let leaves_pos = (14..=18)
        .flat_map(|x| (4..=12).flat_map(move |z| (54..=66).map(move |y| BlockPos { x, y, z })))
        .find(|&pos| {
            connection.bootstrap().gameplay().host().editor().block(pos) == Ok(OAK_LEAVES)
                && in_reach(pos, pos_now)
        })
        .ok_or("expected in-reach OAK_LEAVES near seam")?;
    break_timed(&mut connection, &trace, &mut next_seq, leaves_pos, 6)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(leaves_pos),
        Ok(AIR)
    );
    let log_pos = (14..=18)
        .flat_map(|x| (4..=12).flat_map(move |z| (54..=66).map(move |y| BlockPos { x, y, z })))
        .find(|&pos| {
            connection.bootstrap().gameplay().host().editor().block(pos) == Ok(OAK_LOG)
                && in_reach(pos, pos_now)
        })
        .ok_or("expected in-reach OAK_LOG near seam")?;
    break_timed(&mut connection, &trace, &mut next_seq, log_pos, 60)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(log_pos),
        Ok(AIR)
    );

    // 3. Walk along a verified flat collision-free path to reach SHORT_GRASS cells
    // and test instant break on START + direct & adjacent UseItemOn replacement.
    let walk_flat_to_reach =
        |connection: &mut BoundedConnection<Script>, target: BlockPos| -> Result<(), String> {
            use std::collections::{BTreeMap, VecDeque};
            let path = {
                let host = connection.bootstrap().gameplay().host();
                let editor = host.editor();
                let [px, py, pz] = host.position();
                let start = (px.floor() as i32, pz.floor() as i32);
                let cy = py.floor() as i32;
                let walkable = |x: i32, z: i32| {
                    let below = editor.block(BlockPos { x, y: cy - 1, z });
                    below.is_ok_and(ironleaf_integration::normal_region::is_region_breakable)
                        && below != Ok(SHORT_GRASS)
                        && matches!(
                            editor.block(BlockPos { x, y: cy, z }),
                            Ok(AIR | SHORT_GRASS)
                        )
                        && matches!(
                            editor.block(BlockPos { x, y: cy + 1, z }),
                            Ok(AIR | SHORT_GRASS)
                        )
                };
                let mut prev = BTreeMap::new();
                let mut queue = VecDeque::new();
                prev.insert(start, None);
                queue.push_back(start);
                let mut goal = None;
                while let Some(cur) = queue.pop_front() {
                    let center = [f64::from(cur.0) + 0.5, py, f64::from(cur.1) + 0.5];
                    if in_reach(target, center) && (cur.0 != target.x || cur.1 != target.z) {
                        goal = Some(cur);
                        break;
                    }
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let next = (cur.0 + dx, cur.1 + dz);
                        if !prev.contains_key(&next)
                            && (next.0 - start.0).abs() <= 12
                            && (next.1 - start.1).abs() <= 12
                            && walkable(next.0, next.1)
                        {
                            prev.insert(next, Some(cur));
                            queue.push_back(next);
                        }
                    }
                }
                let mut cur = goal.ok_or_else(|| format!("no flat path to {target:?}"))?;
                let mut path = Vec::new();
                while let Some(Some(parent)) = prev.get(&cur) {
                    path.push(cur);
                    cur = *parent;
                }
                path.reverse();
                path
            };
            for (cx, cz) in path {
                step_toward(connection, &trace, f64::from(cx) + 0.5, f64::from(cz) + 0.5)?;
            }
            Ok(())
        };

    let short_a = BlockPos { x: 20, y: 56, z: 7 };
    let short_b = BlockPos {
        x: 19,
        y: 57,
        z: 12,
    };
    let short_c = BlockPos {
        x: 20,
        y: 56,
        z: 12,
    };
    {
        let editor = connection.bootstrap().gameplay().host().editor();
        assert_eq!(editor.block(short_a), Ok(SHORT_GRASS));
        assert_eq!(editor.block(short_b), Ok(SHORT_GRASS));
        assert_eq!(editor.block(short_c), Ok(SHORT_GRASS));
    }
    walk_flat_to_reach(&mut connection, short_a)?;
    let before = connection
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    // Instant break on START (action=0) without STOP!
    let instant_seq = next_seq;
    next_seq += 1;
    let start_instant = ServerboundGameplay::Action(gameplay::PlayerAction {
        action: 0,
        packed_position: ironleaf_java::packed_position::pack(short_a.x, short_a.y, short_a.z)
            .map_err(show)?,
        face: 1,
        sequence: instant_seq,
    });
    send(&mut connection, &trace, start_instant)?;
    let after_instant = connection
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(short_a),
        Ok(AIR)
    );
    assert_eq!(
        after_instant.ledger.destroyed_material,
        before.ledger.destroyed_material + 1
    );
    assert_eq!(after_instant.ledger.spent_wear, 0);
    assert_eq!(
        after_instant.ground.entries.len(),
        before.ground.entries.len()
    );

    walk_flat_to_reach(&mut connection, short_b)?;
    for _ in 0..25 {
        step(&mut connection)?;
    }
    for _ in 0..2 {
        let count = connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .flatten()
            .find(|s| s.item() == ironleaf_integration::normal_region::DIRT_ITEM)
            .map_or(0, |s| s.count());
        if count >= 2 {
            break;
        }
        let [px, py, pz] = connection.bootstrap().gameplay().host().position();
        let extra_grass = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| (dx, dz)))
            .filter(|&(dx, dz)| (dx, dz) != (0, 0))
            .map(|(dx, dz)| BlockPos {
                x: px.floor() as i32 + dx,
                y: py.floor() as i32 - 1,
                z: pz.floor() as i32 + dz,
            })
            .find(|&p| {
                p != short_b
                    && p != short_c
                    && p != BlockPos {
                        y: short_b.y - 1,
                        ..short_b
                    }
                    && p != BlockPos {
                        y: short_c.y - 1,
                        ..short_c
                    }
                    && connection.bootstrap().gameplay().host().editor().block(p) == Ok(GRASS)
            })
            .ok_or("expected adjacent GRASS to harvest extra DIRT_ITEM")?;
        break_timed(&mut connection, &trace, &mut next_seq, extra_grass, 18)?;
        for _ in 0..45 {
            step(&mut connection)?;
        }
    }
    let (dirt_slot, before_dirt_count) = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.filter(|st| st.item() == ironleaf_integration::normal_region::DIRT_ITEM)
                .map(|st| (i, st.count()))
        })
        .ok_or("expected DIRT_ITEM before SHORT_GRASS replacement")?;
    assert!(
        dirt_slot < 9 && before_dirt_count >= 2,
        "need DIRT_ITEM >= 2 in hotbar, got slot={dirt_slot} count={before_dirt_count}"
    );
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(dirt_slot as i16),
    )?;
    let replace_seq = next_seq;
    next_seq += 1;
    let replace_direct = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand: 0,
        sequence: replace_seq,
        packed_position: ironleaf_java::packed_position::pack(short_b.x, short_b.y, short_b.z)
            .map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
    });
    send(&mut connection, &trace, replace_direct)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(short_b),
        Ok(DIRT)
    );
    walk_flat_to_reach(&mut connection, short_c)?;
    let support_c = BlockPos {
        y: short_c.y - 1,
        ..short_c
    };
    let replace_adj = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand: 0,
        sequence: next_seq,
        packed_position: ironleaf_java::packed_position::pack(
            support_c.x,
            support_c.y,
            support_c.z,
        )
        .map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
    });
    send(&mut connection, &trace, replace_adj)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(short_c), Ok(DIRT));
    let expected_after = (before_dirt_count > 2).then_some(before_dirt_count - 2);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[dirt_slot].map(|s| s.count()),
        expected_after
    );
    let after_replace = host.resource_snapshot().map_err(show)?.ok_or("resources")?;
    assert_eq!(
        after_replace.ledger.material_budget,
        before.ledger.material_budget
    );
    assert_eq!(
        after_replace.ledger.destroyed_material,
        after_instant.ledger.destroyed_material + 2
    );
    Ok(())
}

#[test]
fn normal_region_drops_picks_up_places_dirt_log_and_q_drops_region_items() -> Result<(), String> {
    use ironleaf_integration::normal_region::{
        AIR, DIRT, DIRT_ITEM, GRASS, OAK_LEAVES, OAK_LOG, OAK_LOG_ITEM, region_harvest_drop,
    };
    let (mut connection, trace) =
        ready_normal_region_with(SessionPolicy::Alpha30, YardPolicy::Material64)?;
    let [sx, sy, sz] = connection.bootstrap().gameplay().host().position();
    let spawn_x = sx.floor() as i32;
    let spawn_y = sy as i32;
    let spawn_z = sz.floor() as i32;
    let initial_budget = connection
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger
        .material_budget;

    let mut next_seq = 1_i32;
    let break_timed = |connection: &mut BoundedConnection<Script>,
                       trace: &Rc<RefCell<Trace>>,
                       next_seq: &mut i32,
                       pos: BlockPos,
                       ticks: u32|
     -> Result<(), String> {
        let start_seq = *next_seq;
        *next_seq += 1;
        let start = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 0,
            packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(show)?,
            face: 1,
            sequence: start_seq,
        });
        send(connection, trace, start)?;
        for _ in 0..ticks {
            step(connection)?;
            reply_pending_keepalive(connection, trace)?;
        }
        let stop_seq = *next_seq;
        *next_seq += 1;
        let stop = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 3,
            packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(show)?,
            face: 1,
            sequence: stop_seq,
        });
        send(connection, trace, stop)?;
        Ok(())
    };

    // 1. Break GRASS at (spawn_x + 1, spawn_y - 1, spawn_z) -> spawns DIRT_ITEM, wait 2 ticks to pick up.
    let grass_pos = BlockPos {
        x: spawn_x + 1,
        y: spawn_y - 1,
        z: spawn_z,
    };
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(grass_pos),
        Ok(GRASS)
    );
    break_timed(&mut connection, &trace, &mut next_seq, grass_pos, 18)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .ground_items()
            .iter()
            .any(|g| g.position == grass_pos && g.stack.item() == DIRT_ITEM)
    );
    for _ in 0..11 {
        step(&mut connection)?;
    }
    let dirt_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == DIRT_ITEM && st.count() == 1))
        .ok_or("expected DIRT_ITEM x1 picked up into hotbar")?;

    // 2. Select DIRT_ITEM and mine DIRT beneath grass_pos while holding DIRT_ITEM.
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(dirt_slot as i16),
    )?;
    let dirt_pos = BlockPos {
        y: spawn_y - 2,
        ..grass_pos
    };
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(dirt_pos),
        Ok(DIRT)
    );
    break_timed(&mut connection, &trace, &mut next_seq, dirt_pos, 15)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .ground_items()
            .iter()
            .any(|g| g.position == dirt_pos && g.stack.item() == DIRT_ITEM)
    );

    // 3. Place DIRT_ITEM -> DIRT at grass_pos against (spawn_x, spawn_y - 1, spawn_z) face +X (5).
    let support = BlockPos {
        x: spawn_x,
        y: spawn_y - 1,
        z: spawn_z,
    };
    let place_seq = next_seq;
    next_seq += 1;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            sequence: place_seq,
            packed_position: ironleaf_java::packed_position::pack(support.x, support.y, support.z)
                .map_err(show)?,
            face: 5,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
        }),
    )?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(grass_pos),
        Ok(DIRT)
    );
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[dirt_slot]
            .is_none()
    );

    // 4. Break placed DIRT at grass_pos, pick up DIRT_ITEM, and Q-drop it (action = 5).
    break_timed(&mut connection, &trace, &mut next_seq, grass_pos, 15)?;
    for _ in 0..11 {
        step(&mut connection)?;
    }
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[dirt_slot]
            .is_some_and(|st| st.item() == DIRT_ITEM && st.count() == 1)
    );
    let ground_before_q = connection
        .bootstrap()
        .gameplay()
        .host()
        .ground_items()
        .len();
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 5,
            packed_position: 0,
            face: 0,
            sequence: 0,
        }),
    )?;
    {
        let host = connection.bootstrap().gameplay().host();
        assert!(host.actor().map_err(show)?.inventory.slots()[dirt_slot].is_none());
        assert_eq!(host.ground_items().len(), ground_before_q + 1);
        assert!(host.ground_items().iter().any(|g| g.position
            == BlockPos {
                x: spawn_x,
                y: spawn_y,
                z: spawn_z
            }
            && g.stack.item() == DIRT_ITEM));
    }

    // 5. Walk toward east-seam OAK_LOG & OAK_LEAVES, break both, pick up OAK_LOG_ITEM, and place OAK_LOG.
    for _ in 0..24 {
        let [px, py, pz] = connection.bootstrap().gameplay().host().position();
        let dx = (15.5 - px).clamp(-0.25, 0.25);
        let dz = (6.5 - pz).clamp(-0.25, 0.25);
        if dx.abs() < 1e-6 && dz.abs() < 1e-6 {
            break;
        }
        send(
            &mut connection,
            &trace,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([px + dx, py, pz + dz]),
                rotation: None,
                flags: 1,
            }),
        )?;
        step(&mut connection)?;
    }
    let pos_now = connection.bootstrap().gameplay().host().position();
    let leaves_pos = (14..=18)
        .flat_map(|x| (4..=12).flat_map(move |z| (54..=66).map(move |y| BlockPos { x, y, z })))
        .find(|&pos| {
            connection.bootstrap().gameplay().host().editor().block(pos) == Ok(OAK_LEAVES)
                && (f64::from(pos.x) - pos_now[0]).abs() <= 3.0
                && (f64::from(pos.y) - pos_now[1]).abs() <= 3.0
                && (f64::from(pos.z) - pos_now[2]).abs() <= 3.0
        })
        .ok_or("expected in-reach OAK_LEAVES")?;
    let snap_before_leaves = connection
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    let expected_leaf_drop = region_harvest_drop(
        OAK_LEAVES,
        None,
        leaves_pos,
        snap_before_leaves.ledger.revision,
    );
    break_timed(&mut connection, &trace, &mut next_seq, leaves_pos, 6)?;
    let snap_after_leaves = connection
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    assert_eq!(
        snap_after_leaves.ledger.destroyed_material,
        snap_before_leaves.ledger.destroyed_material + u64::from(expected_leaf_drop.is_none())
    );

    let log_pos = (14..=18)
        .flat_map(|x| (4..=12).flat_map(move |z| (54..=66).map(move |y| BlockPos { x, y, z })))
        .find(|&pos| {
            let editor = connection.bootstrap().gameplay().host().editor();
            editor.block(pos) == Ok(OAK_LOG)
                && editor.block(BlockPos {
                    y: pos.y - 1,
                    ..pos
                }) != Ok(AIR)
                && (f64::from(pos.x) - pos_now[0]).powi(2)
                    + (f64::from(pos.y) - pos_now[1]).powi(2)
                    + (f64::from(pos.z) - pos_now[2]).powi(2)
                    <= 4.0
        })
        .ok_or("expected OAK_LOG within pickup radius")?;
    break_timed(&mut connection, &trace, &mut next_seq, log_pos, 60)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .ground_items()
            .iter()
            .any(|g| g.position == log_pos && g.stack.item() == OAK_LOG_ITEM)
    );
    for _ in 0..11 {
        step(&mut connection)?;
    }
    let log_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == OAK_LOG_ITEM && st.count() == 1))
        .ok_or("expected OAK_LOG_ITEM picked up into hotbar")?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(log_slot as i16),
    )?;
    let log_support = BlockPos {
        y: log_pos.y - 1,
        ..log_pos
    };
    let place_log_seq = next_seq;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            sequence: place_log_seq,
            packed_position: ironleaf_java::packed_position::pack(
                log_support.x,
                log_support.y,
                log_support.z,
            )
            .map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
        }),
    )?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(log_pos), Ok(OAK_LOG));
    assert!(host.actor().map_err(show)?.inventory.slots()[log_slot].is_none());
    let final_snap = host.resource_snapshot().map_err(show)?.ok_or("resources")?;
    assert_eq!(final_snap.ledger.material_budget, initial_budget);
    assert_eq!(final_snap.ledger.spent_wear, 0);
    Ok(())
}

#[test]
fn plains_region_checkpoint_persists_world_inventory_wear_table_view_and_ground_items()
-> Result<(), String> {
    use ironleaf_integration::normal_region::{
        AIR, CRAFTING_TABLE, CRAFTING_TABLE_ITEM, DIRT, DIRT_ITEM, GRASS, OAK_LOG, OAK_LOG_ITEM,
        OAK_PLANKS_ITEM, STICK_ITEM, STONE, WOODEN_PICKAXE_ITEM, region_wire_item_id,
    };
    use ironleaf_java::{
        gameplay_inventory::InventoryStack,
        menu_lifecycle::{CloseContainer, MenuLifecycleLimits, encode_close_container},
        play_inventory_request,
    };
    use ironleaf_storage::host::region::RegionStore;
    use ironleaf_wire::primitive::encode_varint;

    fn push_varint(out: &mut Vec<u8>, value: i32) {
        let (bytes, n) = encode_varint(value);
        out.extend_from_slice(&bytes[..n]);
    }
    fn push_hashed_stack(out: &mut Vec<u8>, stack: Option<InventoryStack>) {
        let Some(stack) = stack else {
            out.push(0);
            return;
        };
        out.push(1);
        push_varint(out, stack.item_id);
        push_varint(out, i32::from(stack.count));
        if let Some(damage) = stack.damage {
            push_varint(out, 1);
            push_varint(out, 3);
            out.extend_from_slice(&play_inventory_request::damage_hash(damage).to_be_bytes());
            push_varint(out, 0);
        } else {
            push_varint(out, 0);
            push_varint(out, 0);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn click(
        connection: &mut BoundedConnection<Script>,
        trace: &Rc<RefCell<Trace>>,
        container_id: i32,
        slot: i16,
        button: i8,
        mode: i32,
        changed: &[(i16, Option<InventoryStack>)],
        carried: Option<InventoryStack>,
    ) -> Result<(), String> {
        let state_id = connection.bootstrap().gameplay().inventory_state();
        let mut payload = Vec::new();
        push_varint(&mut payload, container_id);
        push_varint(&mut payload, state_id);
        payload.extend_from_slice(&slot.to_be_bytes());
        payload.push(button as u8);
        push_varint(&mut payload, mode);
        push_varint(&mut payload, changed.len() as i32);
        for (idx, stack) in changed {
            payload.extend_from_slice(&idx.to_be_bytes());
            push_hashed_stack(&mut payload, *stack);
        }
        push_hashed_stack(&mut payload, carried);
        inject(
            connection,
            trace,
            play_inventory_request::PACKET_ID,
            &payload,
            true,
        )?;
        Ok(())
    }
    fn break_timed(
        connection: &mut BoundedConnection<Script>,
        trace: &Rc<RefCell<Trace>>,
        next_seq: &mut i32,
        pos: BlockPos,
        ticks: u32,
    ) -> Result<(), String> {
        let start_seq = *next_seq;
        *next_seq += 1;
        let start = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 0,
            packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(show)?,
            face: 1,
            sequence: start_seq,
        });
        send(connection, trace, start)?;
        for _ in 0..ticks {
            step(connection)?;
            reply_pending_keepalive(connection, trace)?;
        }
        let stop_seq = *next_seq;
        *next_seq += 1;
        let stop = ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 3,
            packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z)
                .map_err(show)?,
            face: 1,
            sequence: stop_seq,
        });
        send(connection, trace, stop)?;
        Ok(())
    }
    fn stack_wire(item_id: i32, count: u8) -> InventoryStack {
        InventoryStack {
            count,
            item_id,
            damage: None,
        }
    }

    let save_dir =
        std::env::temp_dir().join(format!("ironleaf-plains-region-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&save_dir);
    std::fs::create_dir_all(&save_dir).map_err(|e| e.to_string())?;

    let log_wire = region_wire_item_id(OAK_LOG_ITEM).ok_or("log wire id")?;
    let planks_wire = region_wire_item_id(OAK_PLANKS_ITEM).ok_or("planks wire id")?;
    let stick_wire = region_wire_item_id(STICK_ITEM).ok_or("stick wire id")?;

    let (mut connection, trace) =
        ready_normal_region_with(SessionPolicy::Alpha30, YardPolicy::Material64)?;
    let mut next_seq = 1_i32;

    // 1. Walk to (15.5, py, 6.5) beside the east-seam oak tree and harvest 3 OAK_LOG blocks.
    for _ in 0..24 {
        let [px, py, pz] = connection.bootstrap().gameplay().host().position();
        let dx = (15.5 - px).clamp(-0.25, 0.25);
        let dz = (6.5 - pz).clamp(-0.25, 0.25);
        if dx.abs() < 1e-6 && dz.abs() < 1e-6 {
            break;
        }
        send(
            &mut connection,
            &trace,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([px + dx, py, pz + dz]),
                rotation: None,
                flags: 1,
            }),
        )?;
        step(&mut connection)?;
    }
    let pos_now = connection.bootstrap().gameplay().host().position();
    let log_base = (14..=18)
        .flat_map(|x| (4..=12).flat_map(move |z| (54..=66).map(move |y| BlockPos { x, y, z })))
        .find(|&pos| {
            let editor = connection.bootstrap().gameplay().host().editor();
            editor.block(pos) == Ok(OAK_LOG)
                && editor.block(BlockPos {
                    y: pos.y - 1,
                    ..pos
                }) != Ok(AIR)
                && editor.block(BlockPos {
                    y: pos.y + 1,
                    ..pos
                }) == Ok(OAK_LOG)
                && editor.block(BlockPos {
                    y: pos.y + 2,
                    ..pos
                }) == Ok(OAK_LOG)
                && (f64::from(pos.x) - pos_now[0]).powi(2)
                    + (f64::from(pos.y) - pos_now[1]).powi(2)
                    + (f64::from(pos.z) - pos_now[2]).powi(2)
                    <= 4.0
        })
        .ok_or("expected 3-tall OAK_LOG trunk within pickup radius")?;
    let broken_logs = [
        log_base,
        BlockPos {
            y: log_base.y + 1,
            ..log_base
        },
        BlockPos {
            y: log_base.y + 2,
            ..log_base
        },
    ];
    for pos in broken_logs {
        break_timed(&mut connection, &trace, &mut next_seq, pos, 60)?;
        assert_eq!(
            connection.bootstrap().gameplay().host().editor().block(pos),
            Ok(AIR)
        );
        for _ in 0..11 {
            step(&mut connection)?;
        }
    }
    // Clear the grass block under the trunk, walk into (log_base.x + 0.5, log_base.z + 0.5),
    // jump to collect the second log, pillar 1 DIRT underneath, and jump to collect the third log.
    let under_log = BlockPos {
        y: log_base.y - 1,
        ..log_base
    };
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(under_log),
        Ok(GRASS)
    );
    break_timed(&mut connection, &trace, &mut next_seq, under_log, 18)?;
    for _ in 0..11 {
        step(&mut connection)?;
    }
    for _ in 0..16 {
        let [px, py, pz] = connection.bootstrap().gameplay().host().position();
        let dx = (f64::from(log_base.x) + 0.5 - px).clamp(-0.15, 0.15);
        let dz = (f64::from(log_base.z) + 0.5 - pz).clamp(-0.15, 0.15);
        if dx.abs() < 1e-6 && dz.abs() < 1e-6 {
            break;
        }
        send(
            &mut connection,
            &trace,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([px + dx, py, pz + dz]),
                rotation: None,
                flags: 1,
            }),
        )
        .map_err(|e| format!("step1 into_log move: {e}"))?;
        step(&mut connection).map_err(|e| format!("step1 into_log step: {e}"))?;
    }
    inject(&mut connection, &trace, 0x2b, &[0x10], true)?;
    for _ in 0..4 {
        step(&mut connection)?;
    }
    inject(&mut connection, &trace, 0x2b, &[0], true)?;
    let pillar_dirt_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == DIRT_ITEM))
        .ok_or("expected DIRT_ITEM to pillar")?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(pillar_dirt_slot as i16),
    )?;
    let pillar_support = BlockPos {
        y: under_log.y - 1,
        ..under_log
    };
    let pillar_seq = next_seq;
    next_seq += 1;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            sequence: pillar_seq,
            packed_position: ironleaf_java::packed_position::pack(
                pillar_support.x,
                pillar_support.y,
                pillar_support.z,
            )
            .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
        }),
    )?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(under_log),
        Ok(DIRT)
    );
    for _ in 0..10 {
        step(&mut connection)?;
    }
    inject(&mut connection, &trace, 0x2b, &[0x10], true)?;
    for _ in 0..4 {
        step(&mut connection)?;
    }
    inject(&mut connection, &trace, 0x2b, &[0], true)?;
    for _ in 0..12 {
        step(&mut connection)?;
    }
    let pos_now = connection.bootstrap().gameplay().host().position();
    let log_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == OAK_LOG_ITEM && st.count() >= 3))
        .ok_or_else(|| {
            format!(
                "expected >= 3 OAK_LOG_ITEM in hotbar (log_base={log_base:?}, pos={pos_now:?}, ground={:?})",
                connection.bootstrap().gameplay().host().ground_items()
            )
        })?;
    let collected_logs = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()[log_slot]
        .ok_or("log_slot")?
        .count();

    // 2. Break 1 GRASS block beside player to obtain 1 DIRT_ITEM (later Q-dropped as ground item).
    let player_cell = BlockPos {
        x: pos_now[0].floor() as i32,
        y: pos_now[1].floor() as i32,
        z: pos_now[2].floor() as i32,
    };
    let grass_break_pos = [
        BlockPos {
            x: player_cell.x + 1,
            y: player_cell.y - 1,
            z: player_cell.z,
        },
        BlockPos {
            x: player_cell.x - 1,
            y: player_cell.y - 1,
            z: player_cell.z,
        },
        BlockPos {
            x: player_cell.x,
            y: player_cell.y - 1,
            z: player_cell.z + 1,
        },
    ]
    .into_iter()
    .find(|&p| {
        let editor = connection.bootstrap().gameplay().host().editor();
        editor.block(p) == Ok(GRASS) && editor.block(BlockPos { y: p.y + 1, ..p }) == Ok(AIR)
    })
    .ok_or("expected adjacent exposed GRASS")?;
    break_timed(&mut connection, &trace, &mut next_seq, grass_break_pos, 18)?;
    for _ in 0..11 {
        step(&mut connection)?;
    }

    // 3. Craft collected OAK_LOG -> OAK_PLANKS -> CRAFTING_TABLE + 4 STICKs in 2x2 inventory.
    let logs_u8 = u8::try_from(collected_logs).map_err(|_| "logs_u8")?;
    let expected_planks = logs_u8 * 4;
    let log_wire_slot = (36 + log_slot) as i16;
    click(
        &mut connection,
        &trace,
        0,
        log_wire_slot,
        0,
        0,
        &[(log_wire_slot, None)],
        Some(stack_wire(log_wire, logs_u8)),
    )?;
    click(
        &mut connection,
        &trace,
        0,
        1,
        0,
        0,
        &[(1, Some(stack_wire(log_wire, logs_u8)))],
        None,
    )?;
    for _ in 0..collected_logs {
        click(&mut connection, &trace, 0, 0, 0, 1, &[], None)?;
    }
    let planks_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| {
            s.is_some_and(|st| {
                st.item() == OAK_PLANKS_ITEM && st.count() == u32::from(expected_planks)
            })
        })
        .ok_or("expected crafted OAK_PLANKS_ITEM")?;
    let planks_inv_wire = (36 + planks_slot) as i16;
    click(
        &mut connection,
        &trace,
        0,
        planks_inv_wire,
        0,
        0,
        &[(planks_inv_wire, None)],
        Some(stack_wire(planks_wire, expected_planks)),
    )?;
    for (idx, craft_slot) in [1_i16, 2, 3, 4].into_iter().enumerate() {
        let left = expected_planks - 1 - idx as u8;
        click(
            &mut connection,
            &trace,
            0,
            craft_slot,
            1,
            0,
            &[(craft_slot, Some(stack_wire(planks_wire, 1)))],
            Some(stack_wire(planks_wire, left)),
        )?;
    }
    let mut rem_planks = expected_planks - 4;
    click(
        &mut connection,
        &trace,
        0,
        planks_inv_wire,
        0,
        0,
        &[(planks_inv_wire, Some(stack_wire(planks_wire, rem_planks)))],
        None,
    )?;
    click(&mut connection, &trace, 0, 0, 0, 1, &[], None)?;
    click(
        &mut connection,
        &trace,
        0,
        planks_inv_wire,
        0,
        0,
        &[(planks_inv_wire, None)],
        Some(stack_wire(planks_wire, rem_planks)),
    )?;
    click(
        &mut connection,
        &trace,
        0,
        1,
        1,
        0,
        &[(1, Some(stack_wire(planks_wire, 1)))],
        Some(stack_wire(planks_wire, rem_planks - 1)),
    )?;
    click(
        &mut connection,
        &trace,
        0,
        3,
        1,
        0,
        &[(3, Some(stack_wire(planks_wire, 1)))],
        Some(stack_wire(planks_wire, rem_planks - 2)),
    )?;
    rem_planks -= 2;
    click(
        &mut connection,
        &trace,
        0,
        planks_inv_wire,
        0,
        0,
        &[(planks_inv_wire, Some(stack_wire(planks_wire, rem_planks)))],
        None,
    )?;
    click(&mut connection, &trace, 0, 0, 0, 1, &[], None)?;

    // 4. Place CRAFTING_TABLE in the world beside the player.
    let table_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == CRAFTING_TABLE_ITEM))
        .ok_or("expected CRAFTING_TABLE_ITEM")?;
    let table_support = (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dz| (dx, dz)))
        .filter(|&(dx, dz)| (dx, dz) != (0, 0))
        .map(|(dx, dz)| BlockPos {
            x: player_cell.x + dx,
            y: player_cell.y - 1,
            z: player_cell.z + dz,
        })
        .find(|&p| {
            let above = BlockPos { y: p.y + 1, ..p };
            let editor = connection.bootstrap().gameplay().host().editor();
            p != grass_break_pos && editor.block(p) == Ok(GRASS) && editor.block(above) == Ok(AIR)
        })
        .ok_or("expected adjacent grass support for crafting table")?;
    let table_pos = BlockPos {
        y: table_support.y + 1,
        ..table_support
    };
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(table_slot as i16),
    )?;
    let place_table_seq = next_seq;
    next_seq += 1;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            sequence: place_table_seq,
            packed_position: ironleaf_java::packed_position::pack(
                table_support.x,
                table_support.y,
                table_support.z,
            )
            .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
        }),
    )?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(table_pos),
        Ok(CRAFTING_TABLE)
    );

    // 5. Open 3x3 CRAFTING_TABLE, craft WOODEN_PICKAXE, then close table.
    let open_table_seq = next_seq;
    next_seq += 1;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            sequence: open_table_seq,
            packed_position: ironleaf_java::packed_position::pack(
                table_pos.x,
                table_pos.y,
                table_pos.z,
            )
            .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
        }),
    )?;
    let stick_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == STICK_ITEM && st.count() == 4))
        .ok_or("expected 4 STICK_ITEM")?;
    let planks_table_wire = (37 + planks_slot) as i16;
    let stick_table_wire = (37 + stick_slot) as i16;
    click(
        &mut connection,
        &trace,
        1,
        planks_table_wire,
        0,
        0,
        &[(planks_table_wire, None)],
        Some(stack_wire(planks_wire, rem_planks)),
    )?;
    for (idx, gslot) in [1_i16, 2, 3].into_iter().enumerate() {
        let left = rem_planks - 1 - idx as u8;
        click(
            &mut connection,
            &trace,
            1,
            gslot,
            1,
            0,
            &[(gslot, Some(stack_wire(planks_wire, 1)))],
            Some(stack_wire(planks_wire, left)),
        )?;
    }
    let planks_after_pick = rem_planks - 3;
    click(
        &mut connection,
        &trace,
        1,
        planks_table_wire,
        0,
        0,
        &[(
            planks_table_wire,
            Some(stack_wire(planks_wire, planks_after_pick)),
        )],
        None,
    )?;
    click(
        &mut connection,
        &trace,
        1,
        stick_table_wire,
        0,
        0,
        &[(stick_table_wire, None)],
        Some(stack_wire(stick_wire, 4)),
    )?;
    for (idx, gslot) in [5_i16, 8].into_iter().enumerate() {
        let left = 3 - idx as u8;
        click(
            &mut connection,
            &trace,
            1,
            gslot,
            1,
            0,
            &[(gslot, Some(stack_wire(stick_wire, 1)))],
            Some(stack_wire(stick_wire, left)),
        )?;
    }
    click(
        &mut connection,
        &trace,
        1,
        stick_table_wire,
        0,
        0,
        &[(stick_table_wire, Some(stack_wire(stick_wire, 2)))],
        None,
    )?;
    click(&mut connection, &trace, 1, 0, 0, 1, &[], None)?;
    let close_payload = encode_close_container(
        CloseContainer { container_id: 1 },
        MenuLifecycleLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, 0x13, &close_payload, true)?;

    // 6. Break through DIRT at grass_break_pos column to STONE, then mine STONE once with WOODEN_PICKAXE.
    let pick_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == WOODEN_PICKAXE_ITEM))
        .ok_or("expected WOODEN_PICKAXE_ITEM")?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(pick_slot as i16),
    )?;
    let stone_col = (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dz| (player_cell.x + dx, player_cell.z + dz)))
        .find_map(|(sx, sz)| {
            (1..=4).find_map(|depth| {
                let candidate = BlockPos {
                    x: sx,
                    y: player_cell.y - depth,
                    z: sz,
                };
                (connection
                    .bootstrap()
                    .gameplay()
                    .host()
                    .editor()
                    .block(candidate)
                    == Ok(STONE)
                    && (0..depth).all(|above| {
                        matches!(
                            connection
                                .bootstrap()
                                .gameplay()
                                .host()
                                .editor()
                                .block(BlockPos {
                                    x: sx,
                                    y: player_cell.y - above,
                                    z: sz,
                                }),
                            Ok(AIR | GRASS | DIRT)
                        )
                    }))
                .then_some((sx, sz, candidate))
            })
        })
        .ok_or("expected shallow STONE column within reach")?;
    let (sx, sz, stone_pos) = stone_col;
    for y in ((stone_pos.y + 1)..=player_cell.y).rev() {
        let cell = BlockPos { x: sx, y, z: sz };
        let state = connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(cell)
            .map_err(show)?;
        if state == GRASS || state == DIRT {
            break_timed(&mut connection, &trace, &mut next_seq, cell, 18)?;
            assert_eq!(
                connection
                    .bootstrap()
                    .gameplay()
                    .host()
                    .editor()
                    .block(cell),
                Ok(AIR)
            );
        }
    }
    break_timed(&mut connection, &trace, &mut next_seq, stone_pos, 50)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(stone_pos),
        Ok(AIR)
    );
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .resource_wear_totals(),
        Some((59, 0))
    );

    // 7. Q-drop 1 DIRT_ITEM (stays on ground since we do not advance 40 ticks).
    let dirt_slot = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .position(|s| s.is_some_and(|st| st.item() == DIRT_ITEM))
        .ok_or("expected DIRT_ITEM to drop")?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(dirt_slot as i16),
    )?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::Action(gameplay::PlayerAction {
            action: 5,
            packed_position: 0,
            face: 0,
            sequence: 0,
        }),
    )?;

    // 8. Re-select pickaxe slot, rotate player view, then open 3x3 table and leave 1 STICK_ITEM in grid slot 1!
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(pick_slot as i16),
    )?;
    let expected_rotation = [42.5_f32, -12.0_f32];
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::Move(gameplay::Movement {
            position: None,
            rotation: Some(expected_rotation),
            flags: 1,
        }),
    )?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            sequence: next_seq,
            packed_position: ironleaf_java::packed_position::pack(
                table_pos.x,
                table_pos.y,
                table_pos.z,
            )
            .map_err(show)?,
            face: 1,
            relative_hit: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
        }),
    )?;
    let (reopened_cid, _, _) = connection
        .bootstrap()
        .gameplay()
        .host()
        .region_table()
        .ok_or("reopened region_table")?;
    click(
        &mut connection,
        &trace,
        reopened_cid,
        stick_table_wire,
        0,
        0,
        &[(stick_table_wire, None)],
        Some(stack_wire(stick_wire, 2)),
    )?;
    click(
        &mut connection,
        &trace,
        reopened_cid,
        1,
        1,
        0,
        &[(1, Some(stack_wire(stick_wire, 1)))],
        Some(stack_wire(stick_wire, 1)),
    )?;
    click(
        &mut connection,
        &trace,
        reopened_cid,
        stick_table_wire,
        0,
        0,
        &[(stick_table_wire, Some(stack_wire(stick_wire, 1)))],
        None,
    )?;

    // 9. Retire closed session -> extract parts -> capture RegionCheckpointV1 -> atomic RegionStore::commit.
    let closed = connection.detach_closed();
    let (parts, selected_slot, rotation, wear_totals) =
        closed.into_region_parts().map_err(|e| format!("{e:?}"))?;
    assert_eq!(selected_slot, pick_slot as u8);
    assert_eq!(rotation, expected_rotation);
    assert_eq!(wear_totals, (59, 0));
    let expected_wear = parts.actor.inventory.slots()[pick_slot]
        .and_then(|s| s.wear())
        .ok_or("expected worn wooden pickaxe")?;
    assert!(expected_wear.damage() >= 1);
    let expected_spent_wear = parts
        .resources
        .as_ref()
        .ok_or("resources")?
        .ledger
        .spent_wear;
    assert_eq!(expected_spent_wear, u64::from(expected_wear.damage()));
    let expected_ground_len = parts
        .resources
        .as_ref()
        .ok_or("resources")?
        .ground
        .entries
        .len();
    assert!(expected_ground_len >= 1);

    let player_uuid = [0xAB; 16];
    let saved_generation = {
        let (mut store, existing) = RegionStore::open_or_init(&save_dir).map_err(show)?;
        assert!(existing.is_none());
        let next_gen = store.next_generation().map_err(show)?;
        assert_eq!(next_gen, 1);
        let checkpoint = crate::assembly::capture_region_checkpoint(
            next_gen,
            player_uuid,
            &parts,
            selected_slot,
            rotation,
            wear_totals,
        )?;
        store.commit(&checkpoint).map_err(show)?
    };
    assert_eq!(saved_generation, 1);

    // 10. Reopen RegionStore in a fresh process/worker lifecycle and assemble from saved checkpoint.
    let (mut store2, loaded) = RegionStore::open_or_init(&save_dir).map_err(show)?;
    let loaded = loaded.ok_or("expected saved RegionCheckpointV1 on reopen")?;
    assert_eq!(loaded.generation, 1);
    assert_eq!(loaded.player_uuid, player_uuid);

    let (exchange2, bootstrap2) = crate::assembly::assemble_normal_region_from_checkpoint(
        &loaded,
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
    )?;
    assert_eq!(bootstrap2.policy(), SessionPolicy::Alpha30);
    assert_eq!(bootstrap2.gameplay().selected_slot(), pick_slot as u8);
    assert_eq!(bootstrap2.gameplay().rotation(), expected_rotation);
    {
        let host2 = bootstrap2.gameplay().host();
        assert_eq!(host2.editor().block(table_pos), Ok(CRAFTING_TABLE));
        assert_eq!(host2.editor().block(stone_pos), Ok(AIR));
        for pos in broken_logs {
            assert_eq!(host2.editor().block(pos), Ok(AIR));
        }
        let actor2 = host2.actor().map_err(show)?;
        assert_eq!(actor2.inventory.max_count(), 64);
        assert_eq!(
            actor2.inventory.slots()[pick_slot].and_then(|s| s.wear()),
            Some(expected_wear)
        );
        // Both sticks (1 left in slot + 1 drained from open 3x3 crafting table) are preserved!
        let total_sticks: u32 = actor2
            .inventory
            .slots()
            .iter()
            .flatten()
            .filter(|s| s.item() == STICK_ITEM)
            .map(|s| s.count())
            .sum();
        assert_eq!(total_sticks, 2);
        assert_eq!(host2.ground_items().len(), expected_ground_len);
        assert_eq!(host2.resource_wear_totals(), Some((59, 0)));
        assert_eq!(
            host2
                .resource_snapshot()
                .map_err(show)?
                .ok_or("snap2")?
                .ledger
                .spent_wear,
            expected_spent_wear
        );
    }

    // 11. Pump restored session through KnownPacks -> Finish -> TeleportAccept -> ClientLoaded -> Play,
    //     commit generation 2 cleanly, and verify atomic generation increment.
    let trace2 = Rc::new(RefCell::new(Trace {
        cap: 4096,
        ..Trace::default()
    }));
    let mut conn2 = BoundedConnection::new_bounded(
        Script(trace2.clone()),
        exchange2,
        bootstrap2,
        Instant::now()
            + Duration::from_secs(SessionPolicy::Alpha30.whole_seconds().saturating_sub(1)),
    )
    .map_err(show)?;
    pump(&mut conn2).map_err(|e| format!("conn2 pump: {e}"))?;
    inject(
        &mut conn2,
        &trace2,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        true,
    )
    .map_err(|e| format!("conn2 known_packs: {e}"))?;
    inject(&mut conn2, &trace2, 3, &[], true).map_err(|e| format!("conn2 finish: {e}"))?;
    let pending2 = conn2
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("resumed initial teleport")?;
    let ack2 = teleport::encode_accept(
        TeleportAccept {
            id: pending2.id(),
            position: pending2.position(),
            yaw: expected_rotation[0],
            pitch: expected_rotation[1],
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut conn2, &trace2, 0, ack2.as_bytes(), true).map_err(|e| format!("conn2 ack: {e}"))?;
    inject(&mut conn2, &trace2, 0x2c, &[], true).map_err(|e| format!("conn2 loaded: {e}"))?;
    for _ in 0..9 {
        if conn2.bootstrap().batch_received() {
            break;
        }
        inject(&mut conn2, &trace2, 0x0b, &1_f32.to_be_bytes(), true)
            .map_err(|e| format!("conn2 batch: {e}"))?;
    }
    assert!(conn2.bootstrap().ready_for_actions());
    step(&mut conn2).map_err(|e| format!("conn2 step: {e}"))?;
    assert!(conn2.observation().play_started);
    assert_eq!(
        conn2.bootstrap().gameplay().selected_slot(),
        pick_slot as u8
    );

    let closed2 = conn2.detach_closed();
    let (parts2, sel2, rot2, wear2) = closed2.into_region_parts().map_err(|e| format!("{e:?}"))?;
    let next_gen2 = store2.next_generation().map_err(show)?;
    assert_eq!(next_gen2, 2);
    let checkpoint2 = crate::assembly::capture_region_checkpoint(
        next_gen2,
        player_uuid,
        &parts2,
        sel2,
        rot2,
        wear2,
    )?;
    assert_eq!(store2.commit(&checkpoint2).map_err(show)?, 2);
    drop(store2);
    let _ = std::fs::remove_dir_all(&save_dir);
    Ok(())
}

fn drain_framed_output(trace: &Rc<RefCell<Trace>>) -> Result<Vec<(i32, Vec<u8>)>, String> {
    use ironleaf_wire::frame::{FrameLimits, decode_uncompressed};
    let limits = FrameLimits {
        maximum_body_bytes: 131_072,
        maximum_length_prefix_bytes: 5,
    };
    let mut out = Vec::new();
    let mut borrowed = trace.borrow_mut();
    while let Some(frame) = decode_uncompressed(&borrowed.output, limits).map_err(show)? {
        let id = frame.id;
        let payload = frame.payload.to_vec();
        let consumed = frame.consumed;
        borrowed.output.drain(..consumed);
        out.push((id, payload));
    }
    Ok(out)
}

type DrivenOverworld = (
    BoundedConnection<Script>,
    Rc<RefCell<Trace>>,
    Vec<(i32, Vec<u8>)>,
);

fn drive_overworld_to_play(
    exchange: ironleaf_java::configuration_exchange::ConfigurationExchange,
    bootstrap: CandidateBootstrap,
) -> Result<DrivenOverworld, String> {
    let trace = Rc::new(RefCell::new(Trace {
        cap: 4096,
        ..Trace::default()
    }));
    let mut conn = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
        bootstrap,
        Instant::now()
            + Duration::from_secs(SessionPolicy::Alpha30.whole_seconds().saturating_sub(1)),
    )
    .map_err(show)?;
    pump(&mut conn)?;
    inject(
        &mut conn,
        &trace,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        true,
    )?;
    inject(&mut conn, &trace, 3, &[], true)?;
    let pending = conn
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("missing initial overworld teleport")?;
    let rot = conn.bootstrap().gameplay().rotation();
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: rot[0],
            pitch: rot[1],
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut conn, &trace, 0, ack.as_bytes(), true)?;
    inject(&mut conn, &trace, 0x2c, &[], true)?;
    for _ in 0..9 {
        if conn.bootstrap().batch_received() {
            break;
        }
        inject(&mut conn, &trace, 0x0b, &1_f32.to_be_bytes(), true)?;
    }
    assert!(conn.bootstrap().batch_received());
    assert!(conn.bootstrap().ready_for_actions());
    let preplay_packets = drain_framed_output(&trace)?;
    step(&mut conn).map_err(|e| format!("drive_overworld_to_play step: {e}"))?;
    reply_pending_keepalive(&mut conn, &trace)?;
    assert!(conn.observation().play_started);
    Ok((conn, trace, preplay_packets))
}

fn stream_play_batches_until_idle(
    conn: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<Vec<(i32, Vec<u8>)>, String> {
    let mut collected = Vec::new();
    for round in 0..64 {
        pump(conn).map_err(|e| format!("stream_play round {round} pump: {e}"))?;
        reply_pending_keepalive(conn, trace)?;
        let packets = drain_framed_output(trace)?;
        let ack_needed = packets.iter().any(|(id, _)| *id == 0x0b);
        collected.extend(packets);
        if !ack_needed {
            break;
        }
        inject(conn, trace, 0x0b, &1_f32.to_be_bytes(), true)
            .map_err(|e| format!("stream_play round {round} 0x0b: {e}"))?;
    }
    Ok(collected)
}

fn send_fast(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    packet: ServerboundGameplay,
) -> Result<(), String> {
    let bytes = gameplay::encode_serverbound(
        &packet,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(connection, trace, packet.id(), bytes.as_bytes(), false)
}

fn overworld_break_ticks(state: ironleaf_model::BlockState) -> u32 {
    use ironleaf_integration::normal_region::{
        CRAFTING_TABLE, DIRT, GRASS, OAK_LEAVES, OAK_LOG, OAK_PLANKS, SHORT_GRASS, STONE, SURFACE,
    };
    if state == SHORT_GRASS {
        0
    } else if state == OAK_LEAVES {
        9
    } else if state == DIRT {
        18
    } else if state == GRASS {
        21
    } else if state == OAK_LOG || state == OAK_PLANKS {
        64
    } else if state == CRAFTING_TABLE {
        79
    } else if state == STONE {
        154
    } else if state == SURFACE {
        204
    } else {
        24
    }
}

fn break_overworld_timed(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    next_seq: &mut i32,
    pos: BlockPos,
    ticks: u32,
) -> Result<(), String> {
    let start_seq = *next_seq;
    *next_seq += 1;
    let start = ServerboundGameplay::Action(gameplay::PlayerAction {
        action: 0,
        packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z).map_err(show)?,
        face: 1,
        sequence: start_seq,
    });
    send_fast(connection, trace, start).map_err(|e| format!("break start {pos:?}: {e}"))?;
    if ticks == 0 {
        return Ok(());
    }
    for t in 0..ticks {
        step(connection).map_err(|e| {
            format!(
                "break tick {t} at {pos:?} tp={:?} packets={}: {e}",
                connection.bootstrap().gameplay().pending_teleport(),
                connection.bootstrap().queued_bootstrap()
            )
        })?;
        reply_pending_keepalive(connection, trace)?;
    }
    let stop_seq = *next_seq;
    *next_seq += 1;
    let stop = ServerboundGameplay::Action(gameplay::PlayerAction {
        action: 3,
        packed_position: ironleaf_java::packed_position::pack(pos.x, pos.y, pos.z).map_err(show)?,
        face: 1,
        sequence: stop_seq,
    });
    send_fast(connection, trace, stop).map_err(|e| format!("break stop {pos:?}: {e}"))?;
    for _ in 0..6 {
        if connection.bootstrap().gameplay().host().editor().block(pos)
            == Ok(ironleaf_integration::normal_region::AIR)
        {
            break;
        }
        step(connection)?;
        reply_pending_keepalive(connection, trace)?;
    }
    Ok(())
}

fn walk_to_chunk_x(
    conn: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    next_seq: &mut i32,
    target_chunk_x: i32,
    emitted: &mut Vec<(i32, Vec<u8>)>,
) -> Result<(), String> {
    use ironleaf_integration::normal_region::{AIR, DIRT, DIRT_ITEM, SHORT_GRASS};

    fn column_support_y(
        editor: &ironleaf_integration::edit_owner::ChunkEditor,
        x: i32,
        z: i32,
        near_y: i32,
    ) -> Result<Option<i32>, String> {
        for y in (near_y - 32..=near_y + 12).rev() {
            let below = editor.block(BlockPos { x, y: y - 1, z }).map_err(show)?;
            let body = editor.block(BlockPos { x, y, z }).map_err(show)?;
            let head = editor.block(BlockPos { x, y: y + 1, z }).map_err(show)?;
            if below != AIR && body == AIR && head == AIR {
                return Ok(Some(y));
            }
        }
        Ok(None)
    }

    let target_x = f64::from(target_chunk_x * 16 + 8);
    for step_idx in 0..900 {
        if step_idx > 0 && step_idx % 8 == 0 {
            std::thread::sleep(std::time::Duration::from_millis(65));
        }
        let [mut px, mut py, mut pz] = conn.bootstrap().gameplay().host().position();
        if conn.bootstrap().gameplay().player_chunk().x == target_chunk_x
            && (px - target_x).abs() <= 1.0
        {
            return Ok(());
        }
        let dir = if target_x > px { 1.0 } else { -1.0 };
        let step_dx = (target_x - px).clamp(-0.20, 0.20);
        let next_x = px + step_dx;
        let mut cur_cell_y = py.floor() as i32;
        let x_min = (next_x - 0.31).floor() as i32;
        let x_max = (next_x + 0.31).floor() as i32;
        let px_min = (px - 0.31).floor() as i32;
        let px_max = (px + 0.31).floor() as i32;
        let z_min = (pz - 0.31).floor() as i32;
        let z_max = (pz + 0.31).floor() as i32;
        let leading_x = if dir > 0.0 { x_max } else { x_min };
        let cell_z = pz.floor() as i32;

        // Jump up 1 block over terrain steps with clear headroom instead of mining through hills.
        let mut feet_blocked = false;
        let mut can_step_up = conn
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .is_some_and(|m| m.grounded);
        for bx in x_min.min(px_min)..=x_max.max(px_max) {
            for bz in z_min..=z_max {
                let editor = conn.bootstrap().gameplay().host().editor();
                let at_feet = editor
                    .block(BlockPos {
                        x: bx,
                        y: cur_cell_y,
                        z: bz,
                    })
                    .map_err(show)?;
                if at_feet != AIR && at_feet != SHORT_GRASS && bx >= x_min && bx <= x_max {
                    feet_blocked = true;
                }
                for upper_y in [cur_cell_y + 1, cur_cell_y + 2] {
                    let s = editor
                        .block(BlockPos {
                            x: bx,
                            y: upper_y,
                            z: bz,
                        })
                        .map_err(show)?;
                    if s != AIR && s != SHORT_GRASS {
                        can_step_up = false;
                    }
                }
            }
        }
        if feet_blocked && can_step_up {
            for bx in x_min.min(px_min)..=x_max.max(px_max) {
                for bz in z_min..=z_max {
                    for upper_y in [cur_cell_y + 1, cur_cell_y + 2] {
                        let p = BlockPos {
                            x: bx,
                            y: upper_y,
                            z: bz,
                        };
                        if conn.bootstrap().gameplay().host().editor().block(p) == Ok(SHORT_GRASS) {
                            break_overworld_timed(conn, trace, next_seq, p, 0)?;
                        }
                    }
                }
            }
            inject(conn, trace, 0x2b, &[16], false)?;
            for _ in 0..4 {
                step(conn)?;
                reply_pending_keepalive(conn, trace)?;
                if conn.bootstrap().gameplay().host().position()[1] >= f64::from(cur_cell_y + 1) {
                    break;
                }
            }
            inject(conn, trace, 0x2b, &[0], false)?;
        } else {
            // Clear every solid block intersecting the player AABB at (next_x, cur_cell_y..=cur_cell_y+2, pz).
            for bx in x_min..=x_max {
                for bz in z_min..=z_max {
                    for check_y in [cur_cell_y + 2, cur_cell_y + 1, cur_cell_y] {
                        let check_pos = BlockPos {
                            x: bx,
                            y: check_y,
                            z: bz,
                        };
                        let state = conn
                            .bootstrap()
                            .gameplay()
                            .host()
                            .editor()
                            .block(check_pos)
                            .map_err(show)?;
                        if state != AIR {
                            let ticks = overworld_break_ticks(state);
                            break_overworld_timed(conn, trace, next_seq, check_pos, ticks)?;
                        }
                    }
                }
            }
        }
        [px, py, pz] = conn.bootstrap().gameplay().host().position();
        cur_cell_y = py.floor() as i32;
        let _ = px;
        let mut has_support = false;
        for bx in x_min..=x_max {
            for bz in z_min..=z_max {
                let support = conn
                    .bootstrap()
                    .gameplay()
                    .host()
                    .editor()
                    .block(BlockPos {
                        x: bx,
                        y: cur_cell_y - 1,
                        z: bz,
                    })
                    .map_err(show)?;
                if support != AIR {
                    has_support = true;
                    break;
                }
            }
            if has_support {
                break;
            }
        }
        let below_next = BlockPos {
            x: leading_x,
            y: cur_cell_y - 1,
            z: cell_z,
        };
        let need_bridge = if !has_support {
            !matches!(
                column_support_y(
                    conn.bootstrap().gameplay().host().editor(),
                    leading_x,
                    cell_z,
                    cur_cell_y,
                )?,
                Some(sup_y) if (cur_cell_y - sup_y) <= 2
            )
        } else {
            false
        };
        if need_bridge {
            // Place DIRT from inventory under (next_cell_x, cur_cell_y - 1, cell_z) if missing.
            if let Some(dirt_slot) = conn
                .bootstrap()
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory
                .slots()
                .iter()
                .position(|s| s.is_some_and(|st| st.item() == DIRT_ITEM))
            {
                send(
                    conn,
                    trace,
                    ServerboundGameplay::SelectedSlot(dirt_slot as i16),
                )?;
                let seq = *next_seq;
                *next_seq += 1;
                let anchor_x = leading_x - (dir as i32);
                let anchor = BlockPos {
                    x: anchor_x,
                    y: cur_cell_y - 1,
                    z: cell_z,
                };
                if conn.bootstrap().gameplay().host().editor().block(anchor) == Ok(AIR) {
                    return Err(format!("missing anchor at {anchor:?}"));
                }
                let face = if dir > 0.0 { 5 } else { 4 };
                send(
                    conn,
                    trace,
                    ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
                        hand: 0,
                        sequence: seq,
                        packed_position: ironleaf_java::packed_position::pack(
                            anchor.x, anchor.y, anchor.z,
                        )
                        .map_err(show)?,
                        face,
                        relative_hit: [0.5, 0.5, 0.5],
                        inside: false,
                        world_border_hit: false,
                    }),
                )?;
                assert_eq!(
                    conn.bootstrap()
                        .gameplay()
                        .host()
                        .editor()
                        .block(below_next),
                    Ok(DIRT)
                );
                has_support = true;
            } else {
                // Step horizontally then let gravity drop safely onto lower terrain.
            }
        }
        let grounded_now = conn
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .is_some_and(|m| m.grounded);
        send_fast(
            conn,
            trace,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([next_x, py, pz]),
                rotation: None,
                flags: u8::from(has_support && grounded_now),
            }),
        )
        .map_err(|e| format!("walk move to ({next_x:.2}, {py:.2}, {pz:.2}): {e}"))?;
        step(conn).map_err(|e| {
            format!(
                "walk step at ({next_x:.2}, {py:.2}, {pz:.2}) tp={:?} packets={}: {e}",
                conn.bootstrap().gameplay().pending_teleport(),
                conn.bootstrap().queued_bootstrap()
            )
        })?;
        reply_pending_keepalive(conn, trace)?;
        // Settle gravity if we stepped over a 1-2 block drop.
        for _ in 0..16 {
            let grounded = conn
                .bootstrap()
                .gameplay()
                .host()
                .motion_snapshot()
                .is_some_and(|m| m.grounded);
            if grounded {
                break;
            }
            step(conn)?;
            reply_pending_keepalive(conn, trace)?;
        }
        emitted.extend(stream_play_batches_until_idle(conn, trace)?);
    }
    Err(format!(
        "failed to reach chunk x={target_chunk_x} (at {:?})",
        conn.bootstrap().gameplay().host().position()
    ))
}

#[test]
fn overworld_streaming_join_border_outer_ring_and_chunk_window_shifting() -> Result<(), String> {
    use ironleaf_java::{
        bootstrap_state::{BootstrapState, BootstrapStateLimits, decode_state},
        join::{JoinLimits, decode_join},
        level_setup::{LevelLimits, LevelSetup, decode_level},
    };

    let (exchange, bootstrap) = crate::assembly::assemble_overworld_streaming(
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
    )?;
    let (mut conn, trace, preplay) = drive_overworld_to_play(exchange, bootstrap)?;

    let join_pkt = preplay
        .iter()
        .find(|(id, _)| *id == 0x32)
        .ok_or("missing Join 0x32 packet")?;
    let join = decode_join(
        &join_pkt.1,
        JoinLimits {
            maximum_payload_bytes: 1024,
            maximum_dimensions: 4,
            maximum_identifier_bytes: 128,
        },
    )
    .map_err(show)?;
    assert_eq!(join.fields().chunk_radius, 12);
    assert_eq!(join.fields().simulation_distance, 12);

    let border_pkt = preplay
        .iter()
        .find(|(id, _)| *id == 0x2c)
        .ok_or("missing Border 0x2c packet")?;
    let LevelSetup::Border(border) = decode_level(
        0x2c,
        &border_pkt.1,
        LevelLimits {
            maximum_payload_bytes: 256,
        },
    )
    .map_err(show)?
    else {
        return Err("0x2c did not decode as Border".into());
    };
    assert_eq!(border.center_x, 0.0);
    assert_eq!(border.center_z, 0.0);
    assert_eq!(border.current_size, 59_999_968.0);
    assert_eq!(border.target_size, 59_999_968.0);

    let preplay_chunks = preplay.iter().filter(|(id, _)| *id == 0x2e).count();
    let preplay_bytes: usize = preplay.iter().map(|(_, p)| p.len()).sum();
    assert_eq!(preplay_chunks, 25);
    assert!(preplay_bytes < 768 * 1024);
    assert!(preplay.len() < 256);

    // Stream remaining 616 chunks of the initial 25x25 window in Play (overwriting the 16 void halo chunks).
    let mut play_packets = stream_play_batches_until_idle(&mut conn, &trace)?;
    let outer_chunks = play_packets.iter().filter(|(id, _)| *id == 0x2e).count();
    assert_eq!(outer_chunks, 616);

    // Walk east across the old 48x48 boundary into chunk (2, 0).
    let mut next_seq = 1;
    let mut walk_packets = Vec::new();
    walk_to_chunk_x(&mut conn, &trace, &mut next_seq, 2, &mut walk_packets)?;
    walk_packets.extend(stream_play_batches_until_idle(&mut conn, &trace)?);
    play_packets.extend(walk_packets.iter().cloned());

    let state_limits = BootstrapStateLimits {
        maximum_payload_bytes: 16,
    };
    let mut saw_cache_center_2 = false;
    let mut forgotten_chunks = Vec::new();
    for (id, payload) in &walk_packets {
        if *id == 0x60
            && let Ok(BootstrapState::CacheCenter { x: 2, z: 0 }) =
                decode_state(*id, payload, state_limits)
        {
            saw_cache_center_2 = true;
        }
        if *id == 0x26
            && let Ok(BootstrapState::ForgetChunk { x, z }) =
                decode_state(*id, payload, state_limits)
        {
            forgotten_chunks.push(ironleaf_model::ChunkPos { x, z });
        }
    }
    assert!(saw_cache_center_2, "missing SetChunkCacheCenter (2, 0)");
    assert!(
        forgotten_chunks.contains(&ironleaf_model::ChunkPos { x: -12, z: 0 })
            && forgotten_chunks.contains(&ironleaf_model::ChunkPos { x: -11, z: 0 }),
        "expected left-behind chunks forgotten, got {forgotten_chunks:?}"
    );
    assert!(
        walk_packets.iter().any(|(id, _)| *id == 0x0c)
            && walk_packets.iter().any(|(id, _)| *id == 0x2e)
            && walk_packets.iter().any(|(id, _)| *id == 0x0b),
        "expected streamed entering chunk batches after shift"
    );
    Ok(())
}

#[test]
fn overworld_streaming_out_of_window_edits_and_phase2_checkpoint_upgrade_persist()
-> Result<(), String> {
    use ironleaf_integration::normal_region::{AIR, DIRT};
    use ironleaf_storage::host::region::RegionStore;

    let save_dir = std::env::temp_dir().join(format!(
        "ironleaf-overworld-streaming-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&save_dir);
    let (mut store, loaded) = RegionStore::open_or_init(&save_dir).map_err(show)?;
    assert!(loaded.is_none());
    let player_uuid = [0x22; 16];

    const TEST_RADIUS: i32 = 3;
    // 1. Overworld-streaming (radius=3): break a surface marker block in chunk (0, 0) near spawn,
    //    walk east to chunk (4, 0) so chunk (0, 0) unloads (4 - 0 > 3), then save generation 1.
    let (exchange1, bootstrap1) = crate::assembly::assemble_overworld_streaming_with_radius(
        TEST_RADIUS,
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
    )?;
    let (mut conn1, trace1, _) = drive_overworld_to_play(exchange1, bootstrap1)?;
    let _ = stream_play_batches_until_idle(&mut conn1, &trace1)?;
    let mut next_seq = 1;

    let [px0, py0, pz0] = conn1.bootstrap().gameplay().host().position();
    let cx0 = px0.floor() as i32;
    let cy0 = py0.floor() as i32;
    let cz0 = pz0.floor() as i32;
    let marker_cell = [
        BlockPos {
            x: cx0 - 1,
            y: cy0 - 1,
            z: cz0,
        },
        BlockPos {
            x: cx0 - 1,
            y: cy0 - 1,
            z: cz0 + 1,
        },
        BlockPos {
            x: cx0,
            y: cy0 - 1,
            z: cz0 + 1,
        },
        BlockPos {
            x: cx0 + 1,
            y: cy0 - 1,
            z: cz0 + 1,
        },
        BlockPos {
            x: cx0 + 1,
            y: cy0 - 1,
            z: cz0,
        },
    ]
    .into_iter()
    .find(|&pos| {
        ironleaf_world::chunk_position(pos) == ironleaf_model::ChunkPos { x: 0, z: 0 }
            && conn1.bootstrap().gameplay().host().editor().block(pos) != Ok(AIR)
    })
    .ok_or("expected breakable surface block in chunk (0, 0)")?;
    let marker_state = conn1
        .bootstrap()
        .gameplay()
        .host()
        .editor()
        .block(marker_cell)
        .map_err(show)?;
    break_overworld_timed(
        &mut conn1,
        &trace1,
        &mut next_seq,
        marker_cell,
        overworld_break_ticks(marker_state),
    )?;
    for _ in 0..12 {
        step(&mut conn1)?;
        reply_pending_keepalive(&mut conn1, &trace1)?;
    }
    assert_eq!(
        conn1
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(marker_cell),
        Ok(AIR)
    );

    let mut walk1 = Vec::new();
    walk_to_chunk_x(&mut conn1, &trace1, &mut next_seq, 4, &mut walk1)?;
    let _ = stream_play_batches_until_idle(&mut conn1, &trace1)?;
    assert_eq!(
        conn1.bootstrap().gameplay().player_chunk(),
        ironleaf_model::ChunkPos { x: 4, z: 0 }
    );
    assert!(
        !conn1
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .contains_chunk(ironleaf_model::ChunkPos { x: 0, z: 0 })
    );

    let closed1 = conn1.detach_closed();
    let (parts1, sel1, rot1, wear1) = closed1.into_region_parts().map_err(|e| format!("{e:?}"))?;
    let cp1 = crate::assembly::capture_region_checkpoint(
        store.next_generation().map_err(show)?,
        player_uuid,
        &parts1,
        sel1,
        rot1,
        wear1,
    )?;
    assert_eq!(cp1.center, ironleaf_model::ChunkPos { x: 4, z: 0 });
    assert_eq!(store.commit(&cp1).map_err(show)?, 1);
    drop(store);

    // 2. Reopen at radius=3 in (4, 0) ((0, 0) is unloaded), walk 1 chunk west to
    //    (3, 0) so chunk (0, 0) reloads, and verify the out-of-window block edit persisted!
    let (store2, loaded2) = RegionStore::open_or_init(&save_dir).map_err(show)?;
    let saved_cp1 = loaded2.ok_or("missing committed overworld checkpoint")?;
    let (exchange2, bootstrap2) =
        crate::assembly::assemble_overworld_streaming_from_checkpoint_with_radius(
            &saved_cp1,
            TEST_RADIUS,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )
        .map_err(|e| format!("part2 saved_cp1 restore: {e}"))?;
    let (mut conn2, trace2, _) = drive_overworld_to_play(exchange2, bootstrap2)?;
    assert_eq!(
        conn2.bootstrap().gameplay().player_chunk(),
        ironleaf_model::ChunkPos { x: 4, z: 0 }
    );
    assert!(
        !conn2
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .contains_chunk(ironleaf_model::ChunkPos { x: 0, z: 0 })
    );
    let _ = stream_play_batches_until_idle(&mut conn2, &trace2)?;
    let mut walk2 = Vec::new();
    walk_to_chunk_x(&mut conn2, &trace2, &mut next_seq, 3, &mut walk2)?;
    assert_eq!(
        conn2
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(marker_cell),
        Ok(AIR)
    );
    drop(store2);

    // 3. Upgrade a Phase 2 checkpoint (center=(0,0), player in (1,0)) into overworld-streaming.
    let (exchange_p2, bootstrap_p2) = crate::assembly::assemble_normal_region_preview(
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
    )?;
    let (mut conn_p2, trace_p2, _) = drive_overworld_to_play(exchange_p2, bootstrap_p2)?;
    let mut seq_p2 = 1;
    let mut walk_p2 = Vec::new();
    walk_to_chunk_x(&mut conn_p2, &trace_p2, &mut seq_p2, 1, &mut walk_p2)?;
    assert_eq!(
        conn_p2.bootstrap().gameplay().player_chunk(),
        ironleaf_model::ChunkPos { x: 1, z: 0 }
    );
    let [p2x, p2y, p2z] = conn_p2.bootstrap().gameplay().host().position();
    let c2x = p2x.floor() as i32;
    let c2y = p2y.floor() as i32;
    let c2z = p2z.floor() as i32;
    let p2_edit = [
        BlockPos {
            x: c2x + 1,
            y: c2y - 1,
            z: c2z + 1,
        },
        BlockPos {
            x: c2x + 1,
            y: c2y - 1,
            z: c2z,
        },
        BlockPos {
            x: c2x - 1,
            y: c2y - 1,
            z: c2z + 1,
        },
    ]
    .into_iter()
    .find(|&pos| {
        ironleaf_world::chunk_position(pos) == ironleaf_model::ChunkPos { x: 1, z: 0 }
            && conn_p2.bootstrap().gameplay().host().editor().block(pos) != Ok(AIR)
    })
    .ok_or("expected breakable surface block in chunk (1, 0)")?;
    let p2_state = conn_p2
        .bootstrap()
        .gameplay()
        .host()
        .editor()
        .block(p2_edit)
        .map_err(show)?;
    break_overworld_timed(
        &mut conn_p2,
        &trace_p2,
        &mut seq_p2,
        p2_edit,
        overworld_break_ticks(p2_state),
    )?;
    assert_eq!(
        conn_p2
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(p2_edit),
        Ok(AIR)
    );
    let closed_p2 = conn_p2.detach_closed();
    let (parts_p2, sel_p2, rot_p2, wear_p2) = closed_p2
        .into_region_parts()
        .map_err(|e| format!("{e:?}"))?;
    let cp_p2 = crate::assembly::capture_region_checkpoint(
        1,
        player_uuid,
        &parts_p2,
        sel_p2,
        rot_p2,
        wear_p2,
    )?;
    assert_eq!(cp_p2.center, ironleaf_model::ChunkPos { x: 0, z: 0 });
    let (exchange_up, bootstrap_up) =
        crate::assembly::assemble_overworld_streaming_from_checkpoint(
            &cp_p2,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )?;
    let (conn_up, _, preplay_up) = drive_overworld_to_play(exchange_up, bootstrap_up)?;
    assert_eq!(
        conn_up.bootstrap().gameplay().host().editor().position(),
        ironleaf_model::ChunkPos { x: 1, z: 0 }
    );
    assert_eq!(
        conn_up.bootstrap().gameplay().player_chunk(),
        ironleaf_model::ChunkPos { x: 1, z: 0 }
    );
    let saw_up_center = preplay_up.iter().any(|(id, payload)| {
        *id == 0x60
            && matches!(
                ironleaf_java::bootstrap_state::decode_state(
                    *id,
                    payload,
                    ironleaf_java::bootstrap_state::BootstrapStateLimits {
                        maximum_payload_bytes: 16,
                    },
                ),
                Ok(ironleaf_java::bootstrap_state::BootstrapState::CacheCenter { x: 1, z: 0 })
            )
    });
    assert!(saw_up_center, "missing upgraded SetChunkCacheCenter (1, 0)");
    assert_eq!(
        conn_up
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(p2_edit),
        Ok(AIR)
    );
    assert!(
        conn_up
            .bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .is_some()
    );

    // 4. Upgrade a radius=3 off-origin checkpoint (center=(4, 0) with out-of-window edit in (0, 0))
    //    to radius=12: chunk (0, 0) is immediately resident and conserves material seamlessly.
    let (exchange_r3_to_12, bootstrap_r3_to_12) =
        crate::assembly::assemble_overworld_streaming_from_checkpoint(
            &saved_cp1,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )
        .map_err(|e| format!("part4 saved_cp1 r=3->12 upgrade: {e}"))?;
    let (conn_r3_to_12, _, _) = drive_overworld_to_play(exchange_r3_to_12, bootstrap_r3_to_12)?;
    assert_eq!(
        conn_r3_to_12.bootstrap().gameplay().player_chunk(),
        ironleaf_model::ChunkPos { x: 4, z: 0 }
    );
    assert_eq!(
        conn_r3_to_12
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(marker_cell),
        Ok(AIR)
    );
    assert!(
        conn_r3_to_12
            .bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .is_some()
    );

    // 5. Upgrade a radius=8 checkpoint (off-origin center=(4, 0) with edit in (0, 0)) to radius=12.
    let (exchange_r8_init, bootstrap_r8_init) =
        crate::assembly::assemble_overworld_streaming_from_checkpoint_with_radius(
            &saved_cp1,
            8,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )
        .map_err(|e| format!("part5 r=3->8 prep: {e}"))?;
    let (mut conn_r8, trace_r8, _) = drive_overworld_to_play(exchange_r8_init, bootstrap_r8_init)?;
    let _ = stream_play_batches_until_idle(&mut conn_r8, &trace_r8)?;
    let closed_r8 = conn_r8.detach_closed();
    let (parts_r8, sel_r8, rot_r8, wear_r8) = closed_r8
        .into_region_parts()
        .map_err(|e| format!("{e:?}"))?;
    let cp_r8 = crate::assembly::capture_region_checkpoint(
        saved_cp1.generation + 1,
        player_uuid,
        &parts_r8,
        sel_r8,
        rot_r8,
        wear_r8,
    )?;
    let (exchange_r8_to_12, bootstrap_r8_to_12) =
        crate::assembly::assemble_overworld_streaming_from_checkpoint(
            &cp_r8,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )
        .map_err(|e| format!("part5 cp_r8 r=8->12 upgrade: {e}"))?;
    let (conn_r8_to_12, _, _) = drive_overworld_to_play(exchange_r8_to_12, bootstrap_r8_to_12)?;
    assert_eq!(
        conn_r8_to_12.bootstrap().gameplay().player_chunk(),
        ironleaf_model::ChunkPos { x: 4, z: 0 }
    );
    assert_eq!(
        conn_r8_to_12
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(marker_cell),
        Ok(AIR)
    );
    assert!(
        conn_r8_to_12
            .bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .is_some()
    );
    let _ = DIRT;
    let _ = std::fs::remove_dir_all(&save_dir);
    Ok(())
}

#[test]
fn overworld_streaming_handles_movement_burst_during_chunk_streaming_without_disconnect()
-> Result<(), String> {
    let (exchange, bootstrap) = crate::assembly::assemble_overworld_streaming(
        SessionPolicy::Alpha30,
        YardPolicy::Material64,
    )?;
    let (mut conn, trace, _) = drive_overworld_to_play(exchange, bootstrap)?;

    // 1. Stream all 616 outer chunks in Play and verify each batch stays <= 25 chunks (<= 32 batches).
    let play_packets = stream_play_batches_until_idle(&mut conn, &trace)?;
    assert_eq!(
        play_packets.iter().filter(|(id, _)| *id == 0x2e).count(),
        616
    );
    let mut current_batch: Option<usize> = None;
    let mut outer_batch_count = 0usize;
    for (id, _) in &play_packets {
        match *id {
            0x0c => current_batch = Some(0),
            0x2e => {
                if let Some(count) = &mut current_batch {
                    *count += 1;
                }
            }
            0x0b => {
                let count = current_batch.take().ok_or("0x0b without 0x0c")?;
                assert!(
                    (1..=25).contains(&count),
                    "expected Play chunk batch count in 1..=25, got {count}"
                );
                outer_batch_count += 1;
            }
            _ => {}
        }
    }
    assert!(current_batch.is_none());
    assert!(
        outer_batch_count <= 32,
        "expected <= 32 Play chunk batches for 616 outer chunks, got {outer_batch_count}"
    );

    // 2. Send a 17-packet movement burst without intervening ticks; must not disconnect,
    //    issues ActionLimit + 0x49 correction, recovers on 0x00 ACK, and walks into (1, 0).
    let [px, py, pz] = conn.bootstrap().gameplay().host().position();
    for step_idx in 1..=17 {
        send_fast(
            &mut conn,
            &trace,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([px + 0.05 * f64::from(step_idx), py, pz]),
                rotation: None,
                flags: 1,
            }),
        )
        .map_err(|e| format!("movement burst step {step_idx}: {e}"))?;
    }
    pump(&mut conn)?;
    assert_eq!(
        conn.bootstrap().gameplay().last_movement_refusal(),
        Some(ironleaf_host::gameplay_slice::MovementRefusal::ActionLimit)
    );
    let pending = conn
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("expected 0x49 pending teleport after movement burst")?;
    let burst_outputs = drain_framed_output(&trace)?;
    assert!(burst_outputs.iter().any(|(id, _)| *id == 0x49));

    let rot = conn.bootstrap().gameplay().rotation();
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: rot[0],
            pitch: rot[1],
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut conn, &trace, 0, ack.as_bytes(), true)?;
    assert!(conn.bootstrap().gameplay().pending_teleport().is_none());
    step(&mut conn)?;
    reply_pending_keepalive(&mut conn, &trace)?;

    let mut next_seq = 1;
    let mut walk_packets = Vec::new();
    walk_to_chunk_x(&mut conn, &trace, &mut next_seq, 1, &mut walk_packets)?;
    assert_eq!(
        conn.bootstrap().gameplay().player_chunk(),
        ironleaf_model::ChunkPos { x: 1, z: 0 }
    );
    Ok(())
}
